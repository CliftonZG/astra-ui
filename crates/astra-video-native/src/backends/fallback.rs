//! Cross-platform non-blocking worker-thread software/procedural video backend.
//!
//! [`SoftwareFallbackBackend`] always works in headless CI and on platforms
//! without hardware decode acceleration. Frame generation runs exclusively on a
//! dedicated background thread woken by a condition variable; the UI thread
//! never blocks when issuing commands or polling frames.

use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::capabilities::{NativeVideoTarget, SurfaceKind};
use crate::mailbox::{CoalescingCommandQueue, CoalescingFrameMailbox};
use crate::types::{
    BackendCommand, NativeSurfaceHandle, NativeVideoBackend, NativeVideoError, NativeVideoFrame,
    NativeVideoSource, PlaybackSnapshot, PlaybackState,
};

const DEFAULT_FALLBACK_WIDTH: u32 = 64;
const DEFAULT_FALLBACK_HEIGHT: u32 = 36;
const DEFAULT_FALLBACK_FPS: u32 = 30;
const DEFAULT_FALLBACK_DURATION_MS: u64 = 1_000;
const IDLE_WAIT_TIMEOUT: Duration = Duration::from_millis(50);

struct SharedFallbackState {
    commands: CoalescingCommandQueue,
    mailbox: CoalescingFrameMailbox,
    snapshot: Mutex<PlaybackSnapshot>,
}

struct WorkerPlayback {
    width: u32,
    height: u32,
    frame_interval_ms: u64,
    duration_ms: u64,
    position_ms: u64,
    state: PlaybackState,
    volume: f32,
    muted: bool,
    looping: bool,
    sequence: u64,
    next_frame_at: Instant,
}

impl Default for WorkerPlayback {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            frame_interval_ms: 33,
            duration_ms: 0,
            position_ms: 0,
            state: PlaybackState::Idle,
            volume: 1.0,
            muted: false,
            looping: false,
            sequence: 1,
            next_frame_at: Instant::now(),
        }
    }
}

/// Cross-platform software/procedural video backend backed by a dedicated worker thread.
///
/// Dropping this backend signals shutdown and joins the worker thread cleanly.
pub struct SoftwareFallbackBackend {
    shared: Arc<SharedFallbackState>,
    has_source: bool,
    worker: Option<JoinHandle<()>>,
}

impl Default for SoftwareFallbackBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl SoftwareFallbackBackend {
    /// Creates a new software fallback backend and starts its background worker thread.
    pub fn new() -> Self {
        let shared = Arc::new(SharedFallbackState {
            commands: CoalescingCommandQueue::new(32),
            mailbox: CoalescingFrameMailbox::new(),
            snapshot: Mutex::new(PlaybackSnapshot::default()),
        });
        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("astra-video-sw-worker".to_string())
            .spawn(move || run_worker_loop(worker_shared))
            .ok();
        Self {
            shared,
            has_source: false,
            worker,
        }
    }

    fn update_snapshot_field<F>(&self, update: F)
    where
        F: FnOnce(&mut PlaybackSnapshot),
    {
        match self.shared.snapshot.lock() {
            Ok(mut guard) => update(&mut guard),
            Err(poisoned) => update(&mut poisoned.into_inner()),
        }
    }
}

impl Drop for SoftwareFallbackBackend {
    fn drop(&mut self) {
        self.shared.commands.request_shutdown();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl NativeVideoBackend for SoftwareFallbackBackend {
    fn target(&self) -> NativeVideoTarget {
        NativeVideoTarget::SoftwareFallback
    }

    fn surface_kind(&self) -> SurfaceKind {
        SurfaceKind::SoftwareFallback
    }

    fn open(&mut self, source: NativeVideoSource) -> Result<(), NativeVideoError> {
        source.validate()?;
        let (width, height, _, duration_ms) = resolve_source_params(&source);
        self.has_source = true;
        self.shared.mailbox.clear();
        self.shared.mailbox.reset_counters();
        self.update_snapshot_field(|snap| {
            snap.state = PlaybackState::Paused;
            snap.position_ms = 0;
            snap.duration_ms = duration_ms;
            snap.buffered_ms = duration_ms;
            snap.width = width;
            snap.height = height;
            snap.frames_decoded = 0;
            snap.frames_dropped = 0;
        });
        self.shared.commands.push(BackendCommand::Open(source));
        Ok(())
    }

    fn play(&mut self) -> Result<(), NativeVideoError> {
        if !self.has_source {
            return Err(NativeVideoError::NotOpen);
        }
        self.update_snapshot_field(|snap| snap.state = PlaybackState::Playing);
        self.shared.commands.push(BackendCommand::Play);
        Ok(())
    }

    fn pause(&mut self) -> Result<(), NativeVideoError> {
        if !self.has_source {
            return Err(NativeVideoError::NotOpen);
        }
        self.update_snapshot_field(|snap| snap.state = PlaybackState::Paused);
        self.shared.commands.push(BackendCommand::Pause);
        Ok(())
    }

    fn seek_ms(&mut self, position_ms: u64) -> Result<(), NativeVideoError> {
        if !self.has_source {
            return Err(NativeVideoError::NotOpen);
        }
        self.shared.mailbox.clear();
        self.update_snapshot_field(|snap| {
            let clamped = if snap.duration_ms > 0 {
                position_ms.min(snap.duration_ms)
            } else {
                position_ms
            };
            snap.position_ms = clamped;
        });
        self.shared.commands.push(BackendCommand::SeekMs(position_ms));
        Ok(())
    }

    fn set_volume(&mut self, volume: f32) -> Result<(), NativeVideoError> {
        let clamped = volume.clamp(0.0, 1.0);
        self.update_snapshot_field(|snap| snap.volume = clamped);
        self.shared.commands.push(BackendCommand::SetVolume(clamped));
        Ok(())
    }

    fn set_muted(&mut self, muted: bool) -> Result<(), NativeVideoError> {
        self.update_snapshot_field(|snap| snap.muted = muted);
        self.shared.commands.push(BackendCommand::SetMuted(muted));
        Ok(())
    }

    fn set_looping(&mut self, looping: bool) -> Result<(), NativeVideoError> {
        self.update_snapshot_field(|snap| snap.looping = looping);
        self.shared.commands.push(BackendCommand::SetLooping(looping));
        Ok(())
    }

    fn stop(&mut self) -> Result<(), NativeVideoError> {
        self.has_source = false;
        self.shared.mailbox.clear();
        self.update_snapshot_field(|snap| {
            snap.state = PlaybackState::Idle;
            snap.position_ms = 0;
        });
        self.shared.commands.push(BackendCommand::Stop);
        Ok(())
    }

    fn poll_frame(&mut self) -> Option<NativeVideoFrame> {
        self.shared.mailbox.take()
    }

    fn snapshot(&self) -> PlaybackSnapshot {
        let mut snap = match self.shared.snapshot.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        snap.frames_decoded = self.shared.mailbox.published_count();
        snap.frames_dropped = self.shared.mailbox.dropped_count();
        snap
    }
}

fn resolve_source_params(source: &NativeVideoSource) -> (u32, u32, u64, u64) {
    match source {
        NativeVideoSource::Procedural {
            width,
            height,
            fps,
            duration_ms,
        } => {
            let interval = (1_000 / u64::from((*fps).max(1))).max(1);
            (*width, *height, interval, *duration_ms)
        }
        NativeVideoSource::FilePath(_) | NativeVideoSource::Url(_) => (
            DEFAULT_FALLBACK_WIDTH,
            DEFAULT_FALLBACK_HEIGHT,
            (1_000 / u64::from(DEFAULT_FALLBACK_FPS)).max(1),
            DEFAULT_FALLBACK_DURATION_MS,
        ),
    }
}

fn run_worker_loop(shared: Arc<SharedFallbackState>) {
    let mut playback = WorkerPlayback::default();

    while !shared.commands.is_shutdown() {
        let wait_timeout = next_wait_timeout(&playback);
        let cmds = shared.commands.wait_and_drain(wait_timeout);
        if shared.commands.is_shutdown() {
            break;
        }
        for cmd in cmds {
            apply_command(&shared, &mut playback, cmd);
        }
        if playback.state == PlaybackState::Playing && Instant::now() >= playback.next_frame_at {
            step_playback_frame(&shared, &mut playback);
        }
        sync_snapshot(&shared, &playback);
    }
}

fn next_wait_timeout(playback: &WorkerPlayback) -> Duration {
    if playback.state != PlaybackState::Playing {
        return IDLE_WAIT_TIMEOUT;
    }
    playback
        .next_frame_at
        .saturating_duration_since(Instant::now())
        .min(IDLE_WAIT_TIMEOUT)
}

fn apply_command(
    shared: &SharedFallbackState,
    playback: &mut WorkerPlayback,
    cmd: BackendCommand,
) {
    match cmd {
        BackendCommand::Open(source) => {
            let (width, height, interval_ms, duration_ms) = resolve_source_params(&source);
            playback.width = width;
            playback.height = height;
            playback.frame_interval_ms = interval_ms;
            playback.duration_ms = duration_ms;
            playback.position_ms = 0;
            playback.state = PlaybackState::Paused;
            playback.sequence = 1;
            playback.next_frame_at = Instant::now();
            shared.mailbox.clear();
            shared.mailbox.reset_counters();
        }
        BackendCommand::Play => {
            if playback.width > 0 && playback.height > 0 {
                if playback.state == PlaybackState::Ended {
                    playback.position_ms = 0;
                }
                playback.state = PlaybackState::Playing;
                playback.next_frame_at = Instant::now();
            }
        }
        BackendCommand::Pause => {
            if playback.state == PlaybackState::Playing {
                playback.state = PlaybackState::Paused;
            }
        }
        BackendCommand::SeekMs(pos) => {
            playback.position_ms = pos.min(playback.duration_ms);
            playback.next_frame_at = Instant::now();
            if playback.width > 0 && playback.height > 0 {
                emit_frame(shared, playback);
            }
        }
        BackendCommand::SetVolume(vol) => playback.volume = vol.clamp(0.0, 1.0),
        BackendCommand::SetMuted(muted) => playback.muted = muted,
        BackendCommand::SetLooping(looping) => playback.looping = looping,
        BackendCommand::Stop => {
            playback.state = PlaybackState::Idle;
            playback.position_ms = 0;
            shared.mailbox.clear();
        }
    }
}

fn step_playback_frame(shared: &SharedFallbackState, playback: &mut WorkerPlayback) {
    emit_frame(shared, playback);
    let next_pos = playback.position_ms.saturating_add(playback.frame_interval_ms);
    if next_pos >= playback.duration_ms {
        if playback.looping {
            playback.position_ms = 0;
        } else {
            playback.position_ms = playback.duration_ms;
            playback.state = PlaybackState::Ended;
        }
    } else {
        playback.position_ms = next_pos;
    }
    playback.next_frame_at = Instant::now() + Duration::from_millis(playback.frame_interval_ms);
}

fn emit_frame(shared: &SharedFallbackState, playback: &mut WorkerPlayback) {
    let pixels = render_procedural_rgba(playback.width, playback.height, playback.position_ms);
    let stride = playback.width.saturating_mul(4);
    let frame = NativeVideoFrame {
        pts_ms: playback.position_ms,
        duration_ms: playback.frame_interval_ms,
        width: playback.width,
        height: playback.height,
        sequence: playback.sequence,
        surface: NativeSurfaceHandle::SoftwareRgba {
            width: playback.width,
            height: playback.height,
            stride,
            pixels,
        },
    };
    playback.sequence = playback.sequence.saturating_add(1);
    shared.mailbox.publish(frame);
}

fn sync_snapshot(shared: &SharedFallbackState, playback: &WorkerPlayback) {
    let mut guard = match shared.snapshot.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.state = playback.state.clone();
    guard.position_ms = playback.position_ms;
    guard.duration_ms = playback.duration_ms;
    guard.buffered_ms = playback.duration_ms;
    guard.volume = playback.volume;
    guard.muted = playback.muted;
    guard.looping = playback.looping;
    guard.width = playback.width;
    guard.height = playback.height;
    guard.frames_decoded = shared.mailbox.published_count();
    guard.frames_dropped = shared.mailbox.dropped_count();
}

/// Generates a deterministic procedural RGBA8 frame whose moving scanline encodes `pts_ms`.
fn render_procedural_rgba(width: u32, height: u32, pts_ms: u64) -> Arc<[u8]> {
    let total_bytes = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    let mut buf = vec![0u8; total_bytes];
    let scan_row = if height > 0 {
        ((pts_ms / 16) as u32) % height
    } else {
        0
    };
    let phase = (pts_ms & 0xFF) as u8;

    for y in 0..height {
        let is_scanline = y == scan_row;
        for x in 0..width {
            let offset = ((y * width + x) * 4) as usize;
            if is_scanline {
                buf[offset] = 255;
                buf[offset + 1] = 255;
                buf[offset + 2] = 255;
                buf[offset + 3] = 255;
            } else {
                let r = ((x.saturating_mul(255)) / width.max(1)) as u8;
                let g = ((y.saturating_mul(255)) / height.max(1)) as u8;
                buf[offset] = r.wrapping_add(phase);
                buf[offset + 1] = g;
                buf[offset + 2] = phase;
                buf[offset + 3] = 255;
            }
        }
    }
    Arc::from(buf)
}
