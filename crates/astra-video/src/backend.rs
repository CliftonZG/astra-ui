//! Backend trait and deterministic [`MockVideoBackend`] for testing and procedural playback.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use astra_render::{PendingVideoFrame, VideoPixelFormat, VideoPlanes};

use crate::mailbox::VideoFrameMailbox;
use crate::types::{PlaybackSnapshot, PlaybackState, VideoCapabilities, VideoError, VideoSource};

/// Pluggable video decode/playback backend interface.
pub trait VideoBackend: Send {
    /// Opens a media source for playback.
    fn open(&mut self, source: &VideoSource) -> Result<(), VideoError>;

    /// Starts or resumes playback.
    fn play(&mut self) -> Result<(), VideoError>;

    /// Pauses playback while retaining the current position.
    fn pause(&mut self) -> Result<(), VideoError>;

    /// Seeks to `position_ms` within the active media stream.
    fn seek_ms(&mut self, position_ms: u64) -> Result<(), VideoError>;

    /// Sets linear output volume (`0.0..=1.0`).
    fn set_volume(&mut self, volume: f32);

    /// Sets mute state without overwriting the configured volume.
    fn set_muted(&mut self, muted: bool);

    /// Sets whether playback loops when reaching the end of the stream.
    fn set_looping(&mut self, _looping: bool) {}

    /// Non-blocking poll for the next decoded frame targeting `surface_id`.
    fn poll_frame(&mut self, surface_id: u64) -> Option<PendingVideoFrame>;

    /// Returns the latest playback state snapshot.
    fn snapshot(&self) -> PlaybackSnapshot;

    /// Reports backend decode and format capabilities.
    fn capabilities(&self) -> VideoCapabilities;
}

/// Configuration for [`MockVideoBackend`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MockVideoConfig {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration_ms: u64,
    pub format: VideoPixelFormat,
}

impl Default for MockVideoConfig {
    fn default() -> Self {
        Self {
            width: 64,
            height: 36,
            fps: 30,
            duration_ms: 5_000,
            format: VideoPixelFormat::Nv12,
        }
    }
}

struct WorkerState {
    running: AtomicBool,
    playing: AtomicBool,
    frame_index: AtomicU64,
    surface_id: AtomicU64,
    wake: (Mutex<bool>, Condvar),
}

/// Deterministic test and procedural video backend generating NV12 or RGBA8 frames.
///
/// Works in on-demand tick mode (default, ideal for deterministic unit tests) or with a
/// dedicated background worker thread publishing into a [`VideoFrameMailbox`].
pub struct MockVideoBackend {
    config: MockVideoConfig,
    snapshot: PlaybackSnapshot,
    loaded: bool,
    frame_index: u64,
    worker_state: Option<Arc<WorkerState>>,
    worker_handle: Option<JoinHandle<()>>,
}

impl MockVideoBackend {
    /// Creates an on-demand mock backend with the given configuration.
    #[must_use]
    pub fn new(config: MockVideoConfig) -> Self {
        Self {
            config,
            snapshot: PlaybackSnapshot::default(),
            loaded: false,
            frame_index: 0,
            worker_state: None,
            worker_handle: None,
        }
    }

    /// Creates a mock backend backed by a dedicated worker thread that publishes
    /// deterministic frames into `mailbox` whenever playback is active.
    #[must_use]
    pub fn with_background_worker(
        config: MockVideoConfig,
        surface_id: u64,
        mailbox: VideoFrameMailbox,
    ) -> Self {
        let state = Arc::new(WorkerState {
            running: AtomicBool::new(true),
            playing: AtomicBool::new(false),
            frame_index: AtomicU64::new(0),
            surface_id: AtomicU64::new(surface_id),
            wake: (Mutex::new(false), Condvar::new()),
        });
        let worker_state = Arc::clone(&state);
        let interval = Duration::from_millis((1000 / config.fps.max(1)).max(1) as u64);
        let handle = thread::Builder::new()
            .name("astra-mock-video-worker".to_string())
            .spawn(move || run_mock_worker(worker_state, config, interval, mailbox))
            .ok();

        Self {
            config,
            snapshot: PlaybackSnapshot::default(),
            loaded: false,
            frame_index: 0,
            worker_state: Some(state),
            worker_handle: handle,
        }
    }

    /// Returns the number of frames generated so far in on-demand mode.
    #[must_use]
    pub const fn frame_index(&self) -> u64 {
        self.frame_index
    }

    fn frame_duration_ms(&self) -> u64 {
        (1000 / u64::from(self.config.fps.max(1))).max(1)
    }

    fn notify_worker(&self, playing: bool) {
        if let Some(ws) = &self.worker_state {
            ws.playing.store(playing, Ordering::Release);
            let (lock, cv) = &ws.wake;
            if let Ok(mut guard) = lock.lock() {
                *guard = true;
                cv.notify_one();
            }
        }
    }
}

impl Drop for MockVideoBackend {
    fn drop(&mut self) {
        if let Some(ws) = &self.worker_state {
            ws.running.store(false, Ordering::Release);
            ws.playing.store(false, Ordering::Release);
            let (lock, cv) = &ws.wake;
            if let Ok(mut guard) = lock.lock() {
                *guard = true;
                cv.notify_all();
            }
        }
        if let Some(handle) = self.worker_handle.take() {
            let _ = handle.join();
        }
    }
}

impl VideoBackend for MockVideoBackend {
    fn open(&mut self, source: &VideoSource) -> Result<(), VideoError> {
        if let VideoSource::Url(url) = source {
            if url.trim().is_empty() {
                return Err(VideoError::UnsupportedSource("empty URL".to_string()));
            }
        }
        self.loaded = true;
        self.frame_index = 0;
        self.snapshot.state = PlaybackState::Paused;
        self.snapshot.position_ms = 0;
        self.snapshot.duration_ms = Some(self.config.duration_ms);
        self.snapshot.buffered_ms = self.config.duration_ms;
        self.snapshot.width = self.config.width;
        self.snapshot.height = self.config.height;
        self.notify_worker(false);
        Ok(())
    }

    fn play(&mut self) -> Result<(), VideoError> {
        if !self.loaded {
            return Err(VideoError::NotLoaded);
        }
        if self.snapshot.state == PlaybackState::Ended {
            self.snapshot.position_ms = 0;
            self.frame_index = 0;
        }
        self.snapshot.state = PlaybackState::Playing;
        self.notify_worker(true);
        Ok(())
    }

    fn pause(&mut self) -> Result<(), VideoError> {
        if !self.loaded {
            return Err(VideoError::NotLoaded);
        }
        self.snapshot.state = PlaybackState::Paused;
        self.notify_worker(false);
        Ok(())
    }

    fn seek_ms(&mut self, position_ms: u64) -> Result<(), VideoError> {
        if !self.loaded {
            return Err(VideoError::NotLoaded);
        }
        if position_ms > self.config.duration_ms {
            return Err(VideoError::InvalidSeek(position_ms));
        }
        self.snapshot.position_ms = position_ms;
        self.frame_index = position_ms / self.frame_duration_ms();
        if self.snapshot.state == PlaybackState::Ended {
            self.snapshot.state = PlaybackState::Paused;
        }
        if let Some(ws) = &self.worker_state {
            ws.frame_index.store(self.frame_index, Ordering::Relaxed);
        }
        Ok(())
    }

    fn set_volume(&mut self, volume: f32) {
        if volume.is_finite() {
            self.snapshot.volume = volume.clamp(0.0, 1.0);
        }
    }

    fn set_muted(&mut self, muted: bool) {
        self.snapshot.muted = muted;
    }

    fn set_looping(&mut self, looping: bool) {
        self.snapshot.looping = looping;
    }

    fn poll_frame(&mut self, surface_id: u64) -> Option<PendingVideoFrame> {
        if !self.loaded || self.snapshot.state != PlaybackState::Playing {
            return None;
        }
        if self.worker_state.is_some() {
            return None;
        }
        let pts_ms = self.snapshot.position_ms;
        let frame = generate_mock_frame(surface_id, self.config, self.frame_index, pts_ms);
        self.frame_index = self.frame_index.saturating_add(1);
        let next_pos = pts_ms.saturating_add(self.frame_duration_ms());
        if next_pos >= self.config.duration_ms {
            if self.snapshot.looping {
                self.snapshot.position_ms = 0;
            } else {
                self.snapshot.position_ms = self.config.duration_ms;
                self.snapshot.state = PlaybackState::Ended;
            }
        } else {
            self.snapshot.position_ms = next_pos;
        }
        Some(frame)
    }

    fn snapshot(&self) -> PlaybackSnapshot {
        self.snapshot.clone()
    }

    fn capabilities(&self) -> VideoCapabilities {
        VideoCapabilities {
            hardware_decode: false,
            supports_seek: true,
            supports_audio: false,
            supported_formats: vec![VideoPixelFormat::Nv12, VideoPixelFormat::Rgba8],
        }
    }
}

fn run_mock_worker(
    state: Arc<WorkerState>,
    config: MockVideoConfig,
    interval: Duration,
    mailbox: VideoFrameMailbox,
) {
    let frame_step_ms = interval.as_millis() as u64;
    while state.running.load(Ordering::Acquire) {
        if !state.playing.load(Ordering::Acquire) {
            let (lock, cv) = &state.wake;
            if let Ok(mut guard) = lock.lock() {
                while state.running.load(Ordering::Acquire)
                    && !state.playing.load(Ordering::Acquire)
                {
                    let (g, _) = cv
                        .wait_timeout(guard, Duration::from_millis(50))
                        .unwrap_or_else(|e| e.into_inner());
                    guard = g;
                }
                *guard = false;
            }
            continue;
        }
        let idx = state.frame_index.fetch_add(1, Ordering::Relaxed);
        let sid = state.surface_id.load(Ordering::Relaxed);
        let pts_ms = idx.saturating_mul(frame_step_ms);
        let frame = generate_mock_frame(sid, config, idx, pts_ms);
        mailbox.publish(frame);
        thread::sleep(interval);
    }
}

/// Generates a deterministic mock video frame in NV12 or RGBA8 format.
#[must_use]
pub fn generate_mock_frame(
    surface_id: u64,
    config: MockVideoConfig,
    frame_index: u64,
    pts_ms: u64,
) -> PendingVideoFrame {
    match config.format {
        VideoPixelFormat::Rgba8 => {
            generate_rgba8_frame(surface_id, config.width, config.height, frame_index, pts_ms)
        }
        _ => generate_nv12_frame(surface_id, config.width, config.height, frame_index, pts_ms),
    }
}

/// Generates a deterministic RGBA8 gradient test frame.
#[must_use]
pub fn generate_rgba8_frame(
    surface_id: u64,
    width: u32,
    height: u32,
    frame_index: u64,
    pts_ms: u64,
) -> PendingVideoFrame {
    let w = width.max(2);
    let h = height.max(2);
    let stride = w * 4;
    let mut data = vec![0u8; (stride as usize) * (h as usize)];
    let phase = (frame_index.wrapping_mul(17) & 0xFF) as u8;
    for y in 0..h {
        for x in 0..w {
            let offset = ((y * stride) + x * 4) as usize;
            data[offset] = ((x as u8).wrapping_mul(4)).wrapping_add(phase);
            data[offset + 1] = ((y as u8).wrapping_mul(4)).wrapping_add(phase / 2);
            data[offset + 2] = phase ^ 0x5A;
            data[offset + 3] = 255;
        }
    }
    PendingVideoFrame {
        surface_id,
        width: w,
        height: h,
        format: VideoPixelFormat::Rgba8,
        pts_ms,
        planes: VideoPlanes::Rgba8 { data, stride },
    }
}

/// Generates a deterministic NV12 (Y + interleaved UV) test frame.
#[must_use]
pub fn generate_nv12_frame(
    surface_id: u64,
    width: u32,
    height: u32,
    frame_index: u64,
    pts_ms: u64,
) -> PendingVideoFrame {
    let w = width.max(2);
    let h = height.max(2);
    let y_stride = w;
    let uv_w = w.div_ceil(2);
    let uv_h = h.div_ceil(2);
    let uv_stride = uv_w * 2;
    let phase = (frame_index.wrapping_mul(13) & 0x7F) as u8;

    let mut y_plane = vec![16u8; (y_stride as usize) * (h as usize)];
    for row in 0..h {
        for col in 0..w {
            let luma = 16u8.saturating_add(((col + row) as u8).wrapping_add(phase) % 219);
            y_plane[(row * y_stride + col) as usize] = luma;
        }
    }

    let mut uv_plane = vec![128u8; (uv_stride as usize) * (uv_h as usize)];
    for row in 0..uv_h {
        for col in 0..uv_w {
            let idx = (row * uv_stride + col * 2) as usize;
            uv_plane[idx] = 64u8.wrapping_add(phase);
            uv_plane[idx + 1] = 192u8.wrapping_sub(phase);
        }
    }

    PendingVideoFrame {
        surface_id,
        width: w,
        height: h,
        format: VideoPixelFormat::Nv12,
        pts_ms,
        planes: VideoPlanes::Nv12 {
            y: y_plane,
            y_stride,
            uv: uv_plane,
            uv_stride,
        },
    }
}
