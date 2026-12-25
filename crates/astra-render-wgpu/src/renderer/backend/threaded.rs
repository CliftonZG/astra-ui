//! Dedicated GPU raster/present thread wrapping [`WgpuBackend`] with an atomic single-slot
//! coalescing mailbox so the UI/AppKit/input thread never blocks on `get_current_texture()`
//! or vsync, and the worker never observes a half-resized frame.

use super::mailbox::{Mailbox, NodeUpdate, OverlayFrame, PresentKind, StagedFrame, WorkBatch};
use super::WgpuBackend;
use crate::gpu_cache::GpuFrameStats;
use astra_render::{DisplayList, EffectQuality, Rect, RenderBackend};
use astra_text::FontStyle;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const IDLE_GPU_POLL_DELAY: Duration = Duration::from_millis(150);

#[derive(Clone, Copy)]
enum IdleAction {
    PollGpu,
    ReclaimLayers,
    ShrinkLayers,
}

struct SharedTelemetry {
    atlas_glyphs: AtomicUsize,
    frames_presented: AtomicU64,
    stats: Mutex<GpuFrameStats>,
}

/// Non-blocking wrapper around [`WgpuBackend`] that executes GPU tessellation, surface
/// reconfiguration, and swapchain presentation on a dedicated background thread.
pub struct ThreadedWgpuRenderer {
    mailbox: Arc<(Mutex<Mailbox>, Condvar)>,
    telemetry: Arc<SharedTelemetry>,
    staging: StagedFrame,
    worker: Option<JoinHandle<()>>,
}

impl ThreadedWgpuRenderer {
    /// Spawns a dedicated GPU raster/present thread owning `backend`.
    ///
    /// Callers that need synchronous startup font installation or one-time font metrics
    /// (e.g. `install_studio_fonts`, `measure_width`) should run them on `backend` right
    /// before passing ownership here.
    #[must_use]
    pub fn spawn(backend: WgpuBackend) -> Self {
        let initial_glyphs = backend.atlas_glyph_count();
        let initial_stats = backend.stats;
        let mailbox = Arc::new((Mutex::new(Mailbox::default()), Condvar::new()));
        let telemetry = Arc::new(SharedTelemetry {
            atlas_glyphs: AtomicUsize::new(initial_glyphs),
            frames_presented: AtomicU64::new(backend.frames_presented),
            stats: Mutex::new(initial_stats),
        });

        let worker_mb = Arc::clone(&mailbox);
        let worker_tel = Arc::clone(&telemetry);
        let worker = thread::Builder::new()
            .name("astra-wgpu-present".to_owned())
            .spawn(move || render_thread_loop(backend, worker_mb, worker_tel))
            .expect("spawn astra-wgpu-present thread");

        Self {
            mailbox,
            telemetry,
            staging: StagedFrame::default(),
            worker: Some(worker),
        }
    }

    pub fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
        self.staging.clear_color = Some([r, g, b, a]);
    }

    pub fn set_effect_quality(&mut self, quality: EffectQuality) {
        self.staging.effect_quality = Some(quality);
    }

    pub fn set_scale_factor(&mut self, factor: f64) {
        self.staging.scale_factor = Some(factor);
    }

    pub fn on_resize(&mut self, width: u32, height: u32) {
        // Stage resize locally so it is committed atomically alongside the matching
        // resized backdrop nodes in `present_full_backdrop()` (zero torn resize frames).
        self.staging.resize = Some((width, height));
    }

    /// Pauses or resumes GPU presentation (e.g. mobile `Suspended`/`Resumed` lifecycle).
    pub fn set_paused(&mut self, paused: bool) {
        if let Ok(mut mb) = self.mailbox.0.lock() {
            mb.paused = paused;
            if !paused {
                self.mailbox.1.notify_one();
            }
        }
    }

    #[must_use]
    pub fn atlas_glyph_count(&self) -> usize {
        self.telemetry.atlas_glyphs.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn frames_presented(&self) -> u64 {
        self.telemetry.frames_presented.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn stats(&self) -> GpuFrameStats {
        self.telemetry
            .stats
            .lock()
            .map(|g| *g)
            .unwrap_or_default()
    }

    pub fn begin_overlay(&mut self) {
        self.staging.overlay = None;
    }

    pub fn submit_overlay_styled(
        &mut self,
        list: &DisplayList,
        width: f32,
        height: f32,
        default_style: FontStyle,
    ) {
        self.staging.overlay = Some(OverlayFrame {
            list: list.clone(),
            width,
            height,
            style: default_style,
        });
    }

    pub fn update_backdrop_node(
        &mut self,
        node_id: u64,
        list: &DisplayList,
        width: f32,
        height: f32,
        default_style: FontStyle,
    ) {
        self.staging.updated_backdrop_nodes.insert(
            node_id,
            NodeUpdate {
                list: list.clone(),
                width,
                height,
                style: default_style,
            },
        );
    }

    pub fn remove_backdrop_node(&mut self, node_id: u64) {
        self.staging.updated_backdrop_nodes.remove(&node_id);
        self.staging.removed_backdrop_nodes.push(node_id);
    }

    /// Coalesced no-op on the UI thread; the worker calls `submit_cached_backdrop()` right
    /// before `present_full_backdrop()`.
    pub fn submit_cached_backdrop(&mut self) {}

    fn commit_staged(&mut self, present: PresentKind) {
        let staged = std::mem::take(&mut self.staging);
        if let Ok(mut mb) = self.mailbox.0.lock() {
            mb.apply_staged(staged, present);
            self.mailbox.1.notify_one();
        }
    }

    pub fn present_full_backdrop(&mut self) {
        self.commit_staged(PresentKind::FullBackdrop);
    }

    pub fn present_overlay_partial(&mut self, damage_rects: &[Rect]) {
        self.commit_staged(PresentKind::OverlayPartial(damage_rects.to_vec()));
    }
}

impl Drop for ThreadedWgpuRenderer {
    fn drop(&mut self) {
        if let Ok(mut mb) = self.mailbox.0.lock() {
            mb.shutdown = true;
            self.mailbox.1.notify_one();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn next_idle_wakeup(
    backend: &WgpuBackend,
    idle_poll_deadline: Option<Instant>,
) -> Option<(Duration, IdleAction)> {
    let mut best: Option<(Duration, IdleAction)> = None;
    let mut consider = |dur: Duration, action: IdleAction| {
        if best.is_none_or(|(b, _)| dur < b) {
            best = Some((dur, action));
        }
    };
    if let Some(deadline) = idle_poll_deadline {
        consider(
            deadline.saturating_duration_since(Instant::now()),
            IdleAction::PollGpu,
        );
    }
    if let Some(dur) = backend.time_until_layer_reclaim() {
        consider(dur, IdleAction::ReclaimLayers);
    }
    if let Some(dur) = backend.time_until_layer_shrink() {
        consider(dur, IdleAction::ShrinkLayers);
    }
    best
}

fn render_thread_loop(
    mut backend: WgpuBackend,
    mailbox: Arc<(Mutex<Mailbox>, Condvar)>,
    telemetry: Arc<SharedTelemetry>,
) {
    let mut idle_poll_deadline: Option<Instant> = None;
    loop {
        let mut idle_action: Option<IdleAction> = None;
        let batch = {
            let Ok(mut guard) = mailbox.0.lock() else {
                return;
            };
            while !guard.has_work() {
                if !guard.paused {
                    if let Some((wait_dur, action)) = next_idle_wakeup(&backend, idle_poll_deadline)
                    {
                        if wait_dur.is_zero() {
                            idle_action = Some(action);
                            break;
                        }
                        guard = match mailbox.1.wait_timeout(guard, wait_dur) {
                            Ok((g, _)) => g,
                            Err(_) => return,
                        };
                        continue;
                    }
                }
                guard = match mailbox.1.wait(guard) {
                    Ok(g) => g,
                    Err(_) => return,
                };
            }
            if guard.shutdown {
                return;
            }
            idle_action.is_none().then(|| guard.take_batch())
        };

        with_autorelease_pool(|| {
            if let Some(batch) = batch {
                let presented = batch.pending_frame.is_some();
                apply_work_batch(&mut backend, batch);
                if presented {
                    idle_poll_deadline = Some(Instant::now() + IDLE_GPU_POLL_DELAY);
                }
            } else {
                match idle_action {
                    Some(IdleAction::PollGpu) => {
                        idle_poll_deadline = None;
                        backend.poll_idle_reclaim();
                        release_malloc_pressure();
                    }
                    Some(IdleAction::ReclaimLayers) => {
                        idle_poll_deadline = None;
                        backend.reclaim_idle_layers();
                        release_malloc_pressure();
                    }
                    Some(IdleAction::ShrinkLayers) => {
                        backend.shrink_layers_if_due();
                        idle_poll_deadline = Some(Instant::now() + IDLE_GPU_POLL_DELAY);
                    }
                    None => {}
                }
            }
        });
        telemetry
            .atlas_glyphs
            .store(backend.atlas_glyph_count(), Ordering::Relaxed);
        telemetry
            .frames_presented
            .store(backend.frames_presented, Ordering::Relaxed);
        if let Ok(mut stats) = telemetry.stats.lock() {
            *stats = backend.stats;
        }
    }
}

/// Drains Objective-C autoreleased `MTLTexture` / `CAMetalDrawable` / `MTLCommandBuffer` objects
/// created by `wgpu`'s Metal backend on this background thread (which has no AppKit `NSRunLoop`).
#[cfg(target_os = "macos")]
fn with_autorelease_pool<R>(f: impl FnOnce() -> R) -> R {
    use std::ffi::c_void;
    #[link(name = "objc", kind = "dylib")]
    extern "C" {
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
    }
    struct PoolGuard(*mut c_void);
    impl Drop for PoolGuard {
        fn drop(&mut self) {
            unsafe { objc_autoreleasePoolPop(self.0) };
        }
    }
    let _guard = PoolGuard(unsafe { objc_autoreleasePoolPush() });
    f()
}

#[cfg(not(target_os = "macos"))]
fn with_autorelease_pool<R>(f: impl FnOnce() -> R) -> R {
    f()
}

/// Advises macOS `libmalloc` to return freed/reclaimable small-zone pages (e.g. left over
/// from startup WGSL/naga shader compilation) back to the kernel while the render thread is idle.
#[cfg(target_os = "macos")]
fn release_malloc_pressure() {
    use std::ffi::c_void;
    extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
    }
    unsafe {
        let _ = malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}

#[cfg(not(target_os = "macos"))]
fn release_malloc_pressure() {}

fn apply_work_batch(backend: &mut WgpuBackend, batch: WorkBatch) {
    if let Some([r, g, b, a]) = batch.clear_color {
        backend.set_clear_color(r, g, b, a);
    }
    if let Some(quality) = batch.effect_quality {
        backend.set_effect_quality(quality);
    }
    if let Some(factor) = batch.scale_factor {
        backend.set_scale_factor(factor);
    }
    if let Some((w, h)) = batch.resize {
        backend.on_resize(w, h);
    }
    for id in batch.removed_backdrop_nodes {
        backend.remove_backdrop_node(id);
    }
    for (id, upd) in batch.updated_backdrop_nodes {
        backend.update_backdrop_node(id, &upd.list, upd.width, upd.height, upd.style);
    }
    if let Some(frame) = batch.pending_frame {
        backend.begin_overlay();
        if let Some(ov) = frame.overlay {
            backend.submit_overlay_styled(&ov.list, ov.width, ov.height, ov.style);
        }
        match frame.present {
            PresentKind::FullBackdrop => {
                backend.submit_cached_backdrop();
                backend.present_full_backdrop();
            }
            PresentKind::OverlayPartial(damage) => {
                backend.present_overlay_partial(&damage);
            }
        }
    }
}
