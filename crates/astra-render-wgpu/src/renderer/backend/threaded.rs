//! Dedicated GPU raster/present thread wrapping [`WgpuBackend`] with a single-slot coalesced
//! frame mailbox so the UI/AppKit/input thread never blocks on `get_current_texture()` or vsync.

use super::WgpuBackend;
use crate::gpu_cache::GpuFrameStats;
use astra_render::{DisplayList, EffectQuality, Rect, RenderBackend};
use astra_text::FontStyle;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

#[derive(Clone)]
struct NodeUpdate {
    list: DisplayList,
    width: f32,
    height: f32,
    style: FontStyle,
}

#[derive(Clone)]
struct OverlayFrame {
    list: DisplayList,
    width: f32,
    height: f32,
    style: FontStyle,
}

#[derive(Clone)]
enum PresentKind {
    FullBackdrop,
    OverlayPartial(Vec<Rect>),
}

#[derive(Clone)]
struct PendingFrame {
    overlay: Option<OverlayFrame>,
    present: PresentKind,
}

#[derive(Default)]
struct Mailbox {
    clear_color: Option<[f64; 4]>,
    effect_quality: Option<EffectQuality>,
    scale_factor: Option<f64>,
    resize: Option<(u32, u32)>,
    removed_backdrop_nodes: Vec<u64>,
    updated_backdrop_nodes: BTreeMap<u64, NodeUpdate>,
    pending_frame: Option<PendingFrame>,
    paused: bool,
    shutdown: bool,
}

impl Mailbox {
    fn has_work(&self) -> bool {
        self.shutdown
            || (!self.paused
                && (self.clear_color.is_some()
                    || self.effect_quality.is_some()
                    || self.scale_factor.is_some()
                    || self.resize.is_some()
                    || !self.removed_backdrop_nodes.is_empty()
                    || !self.updated_backdrop_nodes.is_empty()
                    || self.pending_frame.is_some()))
    }

    /// Merges a new present request into the single-slot mailbox without ever downgrading
    /// an unpresented `FullBackdrop` into `OverlayPartial` or dropping damage rects.
    fn merge_present(&mut self, overlay: Option<OverlayFrame>, present: PresentKind) {
        let next_present = match (self.pending_frame.take().map(|p| p.present), present) {
            (Some(PresentKind::FullBackdrop), _) | (_, PresentKind::FullBackdrop) => {
                PresentKind::FullBackdrop
            }
            (Some(PresentKind::OverlayPartial(mut prev)), PresentKind::OverlayPartial(next)) => {
                for r in next {
                    merge_damage_rect(&mut prev, r);
                }
                PresentKind::OverlayPartial(prev)
            }
            (None, PresentKind::OverlayPartial(next)) => {
                let mut merged = Vec::with_capacity(next.len());
                for r in next {
                    merge_damage_rect(&mut merged, r);
                }
                PresentKind::OverlayPartial(merged)
            }
        };
        self.pending_frame = Some(PendingFrame {
            overlay,
            present: next_present,
        });
    }

    fn take_batch(&mut self) -> WorkBatch {
        WorkBatch {
            clear_color: self.clear_color.take(),
            effect_quality: self.effect_quality.take(),
            scale_factor: self.scale_factor.take(),
            resize: self.resize.take(),
            removed_backdrop_nodes: std::mem::take(&mut self.removed_backdrop_nodes),
            updated_backdrop_nodes: std::mem::take(&mut self.updated_backdrop_nodes),
            pending_frame: self.pending_frame.take(),
        }
    }
}

fn merge_damage_rect(rects: &mut Vec<Rect>, mut incoming: Rect) {
    if incoming.width <= 0.0 || incoming.height <= 0.0 {
        return;
    }
    // Collapse any overlapping rects into their union so `draw_damaged_ranges` never
    // double-blends semi-transparent overlays (pipeline glow, ripples, shadows) on coalesce.
    let mut i = 0;
    while i < rects.len() {
        if rects[i].intersect(incoming).is_some() {
            incoming = rects[i].union(incoming);
            rects.swap_remove(i);
        } else {
            i += 1;
        }
    }
    rects.push(incoming);
}

struct WorkBatch {
    clear_color: Option<[f64; 4]>,
    effect_quality: Option<EffectQuality>,
    scale_factor: Option<f64>,
    resize: Option<(u32, u32)>,
    removed_backdrop_nodes: Vec<u64>,
    updated_backdrop_nodes: BTreeMap<u64, NodeUpdate>,
    pending_frame: Option<PendingFrame>,
}

struct SharedTelemetry {
    atlas_glyphs: AtomicUsize,
    frames_presented: AtomicU64,
    stats: Mutex<GpuFrameStats>,
}

/// Non-blocking wrapper around [`WgpuBackend`] that executes GPU tessellation, surface
/// reconfiguration, and swapchain presentation on a dedicated background thread.
///
/// The UI/event thread submits retained node updates and frames into a coalesced single-slot
/// mailbox (holding the lock only for microseconds and never across GPU calls), keeping
/// input, window resize, and macOS Fullscreen Space animations completely unblocked.
pub struct ThreadedWgpuRenderer {
    mailbox: Arc<(Mutex<Mailbox>, Condvar)>,
    telemetry: Arc<SharedTelemetry>,
    staging_overlay: Option<OverlayFrame>,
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
            staging_overlay: None,
            worker: Some(worker),
        }
    }

    pub fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
        if let Ok(mut mb) = self.mailbox.0.lock() {
            mb.clear_color = Some([r, g, b, a]);
        }
    }

    pub fn set_effect_quality(&mut self, quality: EffectQuality) {
        if let Ok(mut mb) = self.mailbox.0.lock() {
            mb.effect_quality = Some(quality);
        }
    }

    pub fn set_scale_factor(&mut self, factor: f64) {
        if let Ok(mut mb) = self.mailbox.0.lock() {
            mb.scale_factor = Some(factor);
        }
    }

    pub fn on_resize(&mut self, width: u32, height: u32) {
        if let Ok(mut mb) = self.mailbox.0.lock() {
            mb.resize = Some((width, height));
            self.mailbox.1.notify_one();
        }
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
        self.staging_overlay = None;
    }

    pub fn submit_overlay_styled(
        &mut self,
        list: &DisplayList,
        width: f32,
        height: f32,
        default_style: FontStyle,
    ) {
        self.staging_overlay = Some(OverlayFrame {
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
        if let Ok(mut mb) = self.mailbox.0.lock() {
            mb.updated_backdrop_nodes.insert(
                node_id,
                NodeUpdate {
                    list: list.clone(),
                    width,
                    height,
                    style: default_style,
                },
            );
        }
    }

    pub fn remove_backdrop_node(&mut self, node_id: u64) {
        if let Ok(mut mb) = self.mailbox.0.lock() {
            mb.updated_backdrop_nodes.remove(&node_id);
            mb.removed_backdrop_nodes.push(node_id);
        }
    }

    /// Coalesced no-op on the UI thread; the worker calls `submit_cached_backdrop()` right
    /// before `present_full_backdrop()`.
    pub fn submit_cached_backdrop(&mut self) {}

    pub fn present_full_backdrop(&mut self) {
        let overlay = self.staging_overlay.take();
        if let Ok(mut mb) = self.mailbox.0.lock() {
            mb.merge_present(overlay, PresentKind::FullBackdrop);
            self.mailbox.1.notify_one();
        }
    }

    pub fn present_overlay_partial(&mut self, damage_rects: &[Rect]) {
        let overlay = self.staging_overlay.take();
        if let Ok(mut mb) = self.mailbox.0.lock() {
            mb.merge_present(overlay, PresentKind::OverlayPartial(damage_rects.to_vec()));
            self.mailbox.1.notify_one();
        }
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

fn render_thread_loop(
    mut backend: WgpuBackend,
    mailbox: Arc<(Mutex<Mailbox>, Condvar)>,
    telemetry: Arc<SharedTelemetry>,
) {
    loop {
        let mut idle_shrink_due = false;
        let batch = {
            let Ok(mut guard) = mailbox.0.lock() else {
                return;
            };
            while !guard.has_work() {
                if !guard.paused {
                    if let Some(wait_dur) = backend.time_until_layer_shrink() {
                        if wait_dur.is_zero() {
                            idle_shrink_due = true;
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
            (!idle_shrink_due).then(|| guard.take_batch())
        };

        with_autorelease_pool(|| {
            if let Some(batch) = batch {
                apply_work_batch(&mut backend, batch);
            } else {
                backend.shrink_layers_if_due();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mailbox_never_downgrades_full_backdrop_to_overlay_partial() {
        let mut mb = Mailbox::default();
        mb.merge_present(None, PresentKind::FullBackdrop);
        mb.merge_present(
            None,
            PresentKind::OverlayPartial(vec![Rect::new(0.0, 0.0, 100.0, 4.0)]),
        );
        let batch = mb.take_batch();
        assert!(matches!(
            batch.pending_frame.map(|f| f.present),
            Some(PresentKind::FullBackdrop)
        ));
    }

    #[test]
    fn mailbox_unions_consecutive_overlay_partial_damage_rects() {
        let mut mb = Mailbox::default();
        let r1 = Rect::new(0.0, 0.0, 100.0, 4.0);
        let r2 = Rect::new(20.0, 50.0, 80.0, 12.0);
        mb.merge_present(None, PresentKind::OverlayPartial(vec![r1]));
        mb.merge_present(None, PresentKind::OverlayPartial(vec![r1, r2]));
        let batch = mb.take_batch();
        match batch.pending_frame.map(|f| f.present) {
            Some(PresentKind::OverlayPartial(rects)) => assert_eq!(rects, vec![r1, r2]),
            _ => panic!("expected merged OverlayPartial"),
        }
    }

    #[test]
    fn mailbox_collapses_overlapping_overlay_damage_to_prevent_double_blend() {
        let mut mb = Mailbox::default();
        let r1 = Rect::new(0.0, 40.0, 1440.0, 2.0);
        let r2 = Rect::new(100.0, 40.0, 400.0, 2.0);
        mb.merge_present(None, PresentKind::OverlayPartial(vec![r1]));
        mb.merge_present(None, PresentKind::OverlayPartial(vec![r2]));
        let batch = mb.take_batch();
        match batch.pending_frame.map(|f| f.present) {
            Some(PresentKind::OverlayPartial(rects)) => assert_eq!(rects, vec![r1]),
            _ => panic!("expected single collapsed OverlayPartial rect"),
        }
    }

    #[test]
    fn mailbox_coalesces_repeated_node_updates_to_latest() {
        let mut mb = Mailbox::default();
        mb.updated_backdrop_nodes.insert(
            4,
            NodeUpdate {
                list: DisplayList::new(),
                width: 800.0,
                height: 600.0,
                style: FontStyle::Sans,
            },
        );
        mb.updated_backdrop_nodes.insert(
            4,
            NodeUpdate {
                list: DisplayList::new(),
                width: 1440.0,
                height: 900.0,
                style: FontStyle::Sans,
            },
        );
        let batch = mb.take_batch();
        assert_eq!(batch.updated_backdrop_nodes.len(), 1);
        assert_eq!(batch.updated_backdrop_nodes[&4].width, 1440.0);
    }
}
