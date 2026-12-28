//! OS-native hardware video decoder backends and zero-copy surface contracts for Astra UI.
//!
//! This crate defines:
//! - [`NativeVideoTarget`] and [`NativeVideoCapabilities::detect()`] for inspecting
//!   hardware decode and zero-copy GPU surface support across Apple, Windows,
//!   Linux (GStreamer & V4L2 M2M), Android, Web, and cross-platform software fallback.
//! - [`NativeVideoBackend`], a strictly non-blocking playback and frame-polling trait.
//! - [`CoalescingFrameMailbox`] and [`CoalescingCommandQueue`], ensuring UI threads
//!   never stall and slow consumers drop stale frames instead of growing unbounded queues.
//! - [`create_native_backend`], a factory selecting the best backend for the current host.
//!
//! All platform adapters compile on Linux and macOS without requiring uninstalled C
//! system libraries by default; optional native FFI bindings are gated behind Cargo
//! features (`avfoundation`, `media-foundation`, `gstreamer-sys`, `android-jni`, `web`).

pub mod backends;
pub mod capabilities;
pub mod factory;
pub mod mailbox;
pub mod types;

pub use backends::{
    AHardwareBufferDescriptor, AndroidBufferFormat, AvFoundationBackend, CvPixelBufferFormat,
    DmaBufDescriptor, DmaBufGuard, DrmFourcc, DrmOverlayDescriptor, DxgiFormat,
    DxgiSurfaceDescriptor, GStreamerBackend, IoSurfaceDescriptor, JniSurfaceTextureBridge,
    LinuxVideoPipelineKind, MediaCodecBackend, MediaFoundationBackend, SoftwareFallbackBackend,
    V4l2M2mConfig, WebExternalImageDescriptor, WebVideoBackend, WebVideoMode,
};
pub use capabilities::{
    BackendPreference, NativeVideoCapabilities, NativeVideoTarget, SurfaceKind,
};
pub use factory::create_native_backend;
pub use mailbox::{CoalescingCommandQueue, CoalescingFrameMailbox};
pub use types::{
    BackendCommand, NativeSurfaceHandle, NativeVideoBackend, NativeVideoError, NativeVideoFrame,
    NativeVideoSource, PlaybackSnapshot, PlaybackState, VideoCodec,
};

#[cfg(test)]
mod tests;
