//! Core types, surface-handle contracts, and the [`NativeVideoBackend`] trait.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use crate::capabilities::{NativeVideoTarget, SurfaceKind};

/// Video codecs that a native hardware decoder may accelerate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoCodec {
    /// H.264 / AVC.
    H264,
    /// H.265 / HEVC.
    Hevc,
    /// VP9.
    Vp9,
    /// AV1.
    Av1,
    /// Uncompressed or procedural RGBA8 software frames.
    SoftwareRgba,
}

/// Source descriptor passed to [`NativeVideoBackend::open`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeVideoSource {
    /// Local filesystem path to a media container.
    FilePath(PathBuf),
    /// Remote or local URI (`https://`, `file://`, `rtsp://`, etc.).
    Url(String),
    /// Deterministic procedural video stream for headless testing and CI.
    Procedural {
        /// Frame width in pixels.
        width: u32,
        /// Frame height in pixels.
        height: u32,
        /// Target frames per second (must be >= 1).
        fps: u32,
        /// Total stream duration in milliseconds.
        duration_ms: u64,
    },
}

impl NativeVideoSource {
    /// Creates a procedural test source with sensible defaults (64x36 @ 30fps, 1s).
    pub fn procedural_test() -> Self {
        Self::Procedural {
            width: 64,
            height: 36,
            fps: 30,
            duration_ms: 1_000,
        }
    }

    /// Validates that the source has non-empty location or non-zero geometry.
    pub fn validate(&self) -> Result<(), NativeVideoError> {
        match self {
            Self::FilePath(path) if path.as_os_str().is_empty() => {
                Err(NativeVideoError::InvalidSource(
                    "file path must not be empty".to_string(),
                ))
            }
            Self::Url(url) if url.trim().is_empty() => Err(NativeVideoError::InvalidSource(
                "URL must not be empty".to_string(),
            )),
            Self::Procedural {
                width,
                height,
                fps,
                duration_ms,
            } if *width == 0 || *height == 0 || *fps == 0 || *duration_ms == 0 => {
                Err(NativeVideoError::InvalidSource(
                    "procedural source requires non-zero width, height, fps, and duration_ms"
                        .to_string(),
                ))
            }
            _ => Ok(()),
        }
    }
}

/// Zero-copy OS surface handle or CPU fallback pixel buffer for a decoded frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeSurfaceHandle {
    /// Apple CoreVideo `IOSurface` identifier (`CVPixelBuffer` -> `IOSurfaceRef`).
    IOSurface {
        /// Global `IOSurfaceID` returned by `IOSurfaceGetID`.
        io_surface_id: u32,
        /// Pixel width of the backing surface.
        width: u32,
        /// Pixel height of the backing surface.
        height: u32,
        /// CoreVideo `OSType` pixel format (e.g. `420v` = `0x34323076`).
        pixel_format: u32,
    },
    /// Windows DXGI shared handle (`ID3D11Texture2D` / `IDXGIResource1`).
    DxgiSharedHandle {
        /// OS NT/shared handle value encoded as `u64`.
        handle: u64,
        /// Surface width in pixels.
        width: u32,
        /// Surface height in pixels.
        height: u32,
        /// `DXGI_FORMAT` numeric value (e.g. `DXGI_FORMAT_NV12 = 103`).
        dxgi_format: u32,
    },
    /// Linux `DMA-BUF` file descriptor exported from GStreamer / VA-API / V4L2 M2M.
    DmaBuf {
        /// Exported `DMA-BUF` file descriptor (`>= 0` when backed by a live fd).
        fd: i32,
        /// Surface width in pixels.
        width: u32,
        /// Surface height in pixels.
        height: u32,
        /// DRM FourCC code (e.g. `NV12`).
        drm_fourcc: u32,
        /// DRM format modifier (0 = linear).
        modifier: u64,
        /// Primary plane row stride in bytes.
        stride: u32,
    },
    /// Android `AHardwareBuffer` pointer bridged from `MediaCodec` / `SurfaceTexture`.
    AHardwareBuffer {
        /// Opaque `AHardwareBuffer*` address (`0` in simulated/headless mode).
        buffer_ptr: usize,
        /// Buffer width in pixels.
        width: u32,
        /// Buffer height in pixels.
        height: u32,
        /// `AHardwareBuffer_Format` numeric code.
        format: u32,
    },
    /// Web `HTMLVideoElement` or WebCodecs `VideoFrame` identifier for WebGPU import.
    WebVideoElement {
        /// Registry handle referencing the JS `HTMLVideoElement` or `VideoFrame`.
        element_id: u64,
        /// Video width in pixels.
        width: u32,
        /// Video height in pixels.
        height: u32,
    },
    /// Embedded Linux DRM/KMS hardware overlay plane reference.
    DrmOverlay {
        /// DRM plane object ID.
        plane_id: u32,
        /// Target CRTC object ID.
        crtc_id: u32,
        /// Active framebuffer ID bound to the plane.
        fb_id: u32,
        /// Surface width in pixels.
        width: u32,
        /// Surface height in pixels.
        height: u32,
    },
    /// Cross-platform CPU RGBA8 frame buffer used by the software fallback backend.
    SoftwareRgba {
        /// Frame width in pixels.
        width: u32,
        /// Frame height in pixels.
        height: u32,
        /// Row stride in bytes (`>= width * 4`).
        stride: u32,
        /// Tightly or stride-packed RGBA8 pixel data.
        pixels: Arc<[u8]>,
    },
}

impl NativeSurfaceHandle {
    /// Returns the [`SurfaceKind`] corresponding to this handle variant.
    pub fn kind(&self) -> SurfaceKind {
        match self {
            Self::IOSurface { .. } => SurfaceKind::IOSurface,
            Self::DxgiSharedHandle { .. } => SurfaceKind::DxgiSharedHandle,
            Self::DmaBuf { .. } => SurfaceKind::DmaBuf,
            Self::AHardwareBuffer { .. } => SurfaceKind::AHardwareBuffer,
            Self::WebVideoElement { .. } => SurfaceKind::WebVideoElement,
            Self::DrmOverlay { .. } => SurfaceKind::DrmOverlay,
            Self::SoftwareRgba { .. } => SurfaceKind::SoftwareFallback,
        }
    }
}

/// A decoded video frame emitted by a [`NativeVideoBackend`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeVideoFrame {
    /// Presentation timestamp in milliseconds.
    pub pts_ms: u64,
    /// Nominal frame duration in milliseconds.
    pub duration_ms: u64,
    /// Decoded frame width in pixels.
    pub width: u32,
    /// Decoded frame height in pixels.
    pub height: u32,
    /// Monotonically increasing frame sequence number from this backend.
    pub sequence: u64,
    /// Zero-copy OS handle or software RGBA8 buffer.
    pub surface: NativeSurfaceHandle,
}

/// Lifecycle state of a native video decoder backend.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PlaybackState {
    /// No media source has been opened yet.
    #[default]
    Idle,
    /// Media source is being opened or pipeline is prerolling.
    Loading,
    /// Actively decoding and advancing presentation timestamps.
    Playing,
    /// Media is open and ready, but playback clock is paused.
    Paused,
    /// Reached end of stream (unless looping is enabled).
    Ended,
    /// Unrecoverable or pipeline-reported error state.
    Error(String),
}

/// Point-in-time snapshot of backend playback state and telemetry.
///
/// Reading a snapshot is guaranteed to be non-blocking so the UI thread can
/// query playback progress every frame without stalling.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackSnapshot {
    /// Current lifecycle state.
    pub state: PlaybackState,
    /// Current playback position in milliseconds.
    pub position_ms: u64,
    /// Total known duration in milliseconds (`0` for live/unknown streams).
    pub duration_ms: u64,
    /// Buffered media horizon in milliseconds.
    pub buffered_ms: u64,
    /// Linear output volume in `0.0..=1.0`.
    pub volume: f32,
    /// Whether audio output is muted.
    pub muted: bool,
    /// Whether playback restarts automatically at `duration_ms`.
    pub looping: bool,
    /// Active video frame width in pixels (`0` before open).
    pub width: u32,
    /// Active video frame height in pixels (`0` before open).
    pub height: u32,
    /// Total frames decoded since backend creation or last open.
    pub frames_decoded: u64,
    /// Total decoded frames overwritten before the UI thread polled them.
    pub frames_dropped: u64,
}

impl Default for PlaybackSnapshot {
    fn default() -> Self {
        Self {
            state: PlaybackState::Idle,
            position_ms: 0,
            duration_ms: 0,
            buffered_ms: 0,
            volume: 1.0,
            muted: false,
            looping: false,
            width: 0,
            height: 0,
            frames_decoded: 0,
            frames_dropped: 0,
        }
    }
}

/// Commands queued from the UI thread to a native decoder worker or pipeline.
#[derive(Debug, Clone, PartialEq)]
pub enum BackendCommand {
    /// Open a new video source and reset playback position.
    Open(NativeVideoSource),
    /// Start or resume playback.
    Play,
    /// Pause playback while retaining the current surface.
    Pause,
    /// Seek to the given presentation timestamp in milliseconds.
    SeekMs(u64),
    /// Set linear audio volume (`0.0..=1.0`).
    SetVolume(f32),
    /// Toggle mute state.
    SetMuted(bool),
    /// Toggle loop-at-end behavior.
    SetLooping(bool),
    /// Stop playback and return to [`PlaybackState::Idle`].
    Stop,
}

/// Actionable error type returned by native video backend operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeVideoError {
    /// The requested backend target is not available on this host OS/architecture.
    UnsupportedTarget {
        /// Target requested by the caller.
        requested: NativeVideoTarget,
        /// Human-readable reason explaining how to fix or fall back.
        reason: String,
    },
    /// The provided [`NativeVideoSource`] failed validation.
    InvalidSource(String),
    /// An operation requiring an open source (e.g. `play`, `seek_ms`) was called while idle.
    NotOpen,
    /// The underlying OS media pipeline reported an error.
    PipelineError(String),
}

impl fmt::Display for NativeVideoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedTarget { requested, reason } => {
                write!(f, "native video target {requested:?} unavailable: {reason}")
            }
            Self::InvalidSource(msg) => write!(f, "invalid video source: {msg}"),
            Self::NotOpen => write!(
                f,
                "cannot control playback before calling open() with a valid NativeVideoSource"
            ),
            Self::PipelineError(msg) => write!(f, "native video pipeline error: {msg}"),
        }
    }
}

impl std::error::Error for NativeVideoError {}

/// Unified, non-blocking interface implemented by every OS-native video backend.
///
/// All methods on this trait **must never block** the calling UI/event thread:
/// media I/O, hardware decoding, and frame pacing happen asynchronously on
/// dedicated worker threads or OS media queues, while [`poll_frame`](Self::poll_frame)
/// drains at most the latest coalesced frame.
pub trait NativeVideoBackend: Send {
    /// Identifies which OS backend implementation this instance represents.
    fn target(&self) -> NativeVideoTarget;

    /// Returns the primary zero-copy (or software) surface kind emitted by this backend.
    fn surface_kind(&self) -> SurfaceKind;

    /// Opens a media source asynchronously and resets playback state.
    fn open(&mut self, source: NativeVideoSource) -> Result<(), NativeVideoError>;

    /// Starts or resumes decoding and presentation.
    fn play(&mut self) -> Result<(), NativeVideoError>;

    /// Pauses decoding/clock advancement without releasing the current media source.
    fn pause(&mut self) -> Result<(), NativeVideoError>;

    /// Requests a seek to `position_ms`. Rapid seeks coalesce to the latest target.
    fn seek_ms(&mut self, position_ms: u64) -> Result<(), NativeVideoError>;

    /// Updates linear audio volume (clamped to `0.0..=1.0`).
    fn set_volume(&mut self, volume: f32) -> Result<(), NativeVideoError>;

    /// Enables or disables audio mute.
    fn set_muted(&mut self, muted: bool) -> Result<(), NativeVideoError>;

    /// Enables or disables automatic restart upon reaching end-of-stream.
    fn set_looping(&mut self, looping: bool) -> Result<(), NativeVideoError>;

    /// Stops playback and transitions back to [`PlaybackState::Idle`].
    fn stop(&mut self) -> Result<(), NativeVideoError>;

    /// Non-blocking poll for the latest decoded frame.
    ///
    /// Returns `None` if no new frame has been produced since the last poll.
    fn poll_frame(&mut self) -> Option<NativeVideoFrame>;

    /// Returns a non-blocking snapshot of current playback state and counters.
    fn snapshot(&self) -> PlaybackSnapshot;
}
