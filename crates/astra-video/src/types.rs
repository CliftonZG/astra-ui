//! Core playback source, state, snapshot, capability, and error types.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use astra_render::VideoPixelFormat;
use serde::{Deserialize, Serialize};

/// Input media source opened by a [`crate::VideoBackend`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoSource {
    /// Local filesystem media path.
    Path(PathBuf),
    /// Remote HTTP(S)/HLS/RTSP stream URL.
    Url(String),
    /// In-memory encoded media container bytes.
    Bytes(Arc<[u8]>),
    /// Synthetic procedural stream (used by [`crate::MockVideoBackend`] and tests).
    Procedural,
}

impl VideoSource {
    /// Creates a [`VideoSource::Path`] from any path-like value.
    #[must_use]
    pub fn from_path(path: impl Into<PathBuf>) -> Self {
        Self::Path(path.into())
    }

    /// Creates a [`VideoSource::Url`] from any string-like value.
    #[must_use]
    pub fn from_url(url: impl Into<String>) -> Self {
        Self::Url(url.into())
    }

    /// Creates a [`VideoSource::Bytes`] from owned or shared bytes.
    #[must_use]
    pub fn from_bytes(bytes: impl Into<Arc<[u8]>>) -> Self {
        Self::Bytes(bytes.into())
    }
}

/// Lifecycle state of a video playback session.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PlaybackState {
    #[default]
    Idle,
    Loading,
    Playing,
    Paused,
    Ended,
    Error(String),
}

/// Immutable point-in-time snapshot of playback status for UI binding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaybackSnapshot {
    pub state: PlaybackState,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
    pub buffered_ms: u64,
    pub volume: f32,
    pub muted: bool,
    pub looping: bool,
    pub width: u32,
    pub height: u32,
}

impl Default for PlaybackSnapshot {
    fn default() -> Self {
        Self {
            state: PlaybackState::Idle,
            position_ms: 0,
            duration_ms: None,
            buffered_ms: 0,
            volume: 1.0,
            muted: false,
            looping: false,
            width: 0,
            height: 0,
        }
    }
}

/// Feature and pixel-format capabilities advertised by a [`crate::VideoBackend`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct VideoCapabilities {
    pub hardware_decode: bool,
    pub supports_seek: bool,
    pub supports_audio: bool,
    pub supported_formats: Vec<VideoPixelFormat>,
}

/// Recoverable error returned by [`crate::VideoBackend`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoError {
    /// Backend cannot open the provided [`VideoSource`] variant or URI scheme.
    UnsupportedSource(String),
    /// Decoding or demuxing failed.
    DecodeFailed(String),
    /// Operation requires an open media source first.
    NotLoaded,
    /// Seek target is unsupported or out of range.
    InvalidSeek(u64),
    /// Generic backend-specific failure.
    Backend(String),
}

impl fmt::Display for VideoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSource(msg) => write!(f, "unsupported video source: {msg}"),
            Self::DecodeFailed(msg) => write!(f, "video decode failed: {msg}"),
            Self::NotLoaded => write!(f, "no video source is loaded"),
            Self::InvalidSeek(ms) => write!(f, "invalid seek position: {ms} ms"),
            Self::Backend(msg) => write!(f, "video backend error: {msg}"),
        }
    }
}

impl std::error::Error for VideoError {}
