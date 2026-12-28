//! Android `MediaCodec` video decoder backend (`SurfaceTexture` / `AHardwareBuffer` JNI bridge).
//!
//! Compiles on all hosts (including Linux CI and macOS) without requiring the
//! Android NDK so the JNI bridge contract and `AHardwareBuffer` descriptor
//! validation are continuously tested.

use crate::backends::NativeBackendCore;
use crate::capabilities::{NativeVideoTarget, SurfaceKind};
use crate::types::{
    BackendCommand, NativeSurfaceHandle, NativeVideoBackend, NativeVideoError, NativeVideoFrame,
    NativeVideoSource, PlaybackSnapshot,
};

/// Android `AHardwareBuffer_Format` constants used by `MediaCodec` / `ImageReader`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AndroidBufferFormat {
    /// `AHARDWAREBUFFER_FORMAT_Y8Cb8Cr8_420` (0x23).
    YCbCr420_888,
    /// `AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM` (1).
    Rgba8888,
    /// `AHARDWAREBUFFER_FORMAT_IMPLEMENTATION_DEFINED` (0x22) for `SurfaceTexture`.
    ImplementationDefined,
}

impl AndroidBufferFormat {
    /// Returns the numeric NDK `AHardwareBuffer_Format` code.
    pub const fn raw(self) -> u32 {
        match self {
            Self::YCbCr420_888 => 0x23,
            Self::Rgba8888 => 1,
            Self::ImplementationDefined => 0x22,
        }
    }
}

/// Zero-copy `AHardwareBuffer` descriptor bridged from Android `MediaCodec` / `ImageReader`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AHardwareBufferDescriptor {
    /// Opaque `AHardwareBuffer*` pointer encoded as `usize`.
    pub buffer_ptr: usize,
    /// Buffer width in pixels.
    pub width: u32,
    /// Buffer height in pixels.
    pub height: u32,
    /// Android hardware buffer pixel format.
    pub format: AndroidBufferFormat,
}

impl AHardwareBufferDescriptor {
    /// Validates that the buffer pointer and dimensions are non-zero.
    pub fn validate(&self) -> Result<(), NativeVideoError> {
        if self.buffer_ptr == 0 || self.width == 0 || self.height == 0 {
            return Err(NativeVideoError::PipelineError(
                "AHardwareBufferDescriptor requires non-zero buffer_ptr, width, and height"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// Converts this descriptor into a [`NativeSurfaceHandle::AHardwareBuffer`].
    pub fn into_handle(self) -> NativeSurfaceHandle {
        NativeSurfaceHandle::AHardwareBuffer {
            buffer_ptr: self.buffer_ptr,
            width: self.width,
            height: self.height,
            format: self.format.raw(),
        }
    }
}

/// JNI bridge state connecting Kotlin/Java `SurfaceTexture` callbacks to Rust.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JniSurfaceTextureBridge {
    /// Global JNI object reference ID for the `SurfaceTexture` (0 when detached).
    pub surface_texture_ref: u64,
    /// Monotonic count of `onFrameAvailable` callbacks received from JNI.
    pub frames_signaled: u64,
    /// Latest 4x4 `SurfaceTexture.getTransformMatrix` (column-major).
    pub transform_matrix: [u32; 16],
}

impl JniSurfaceTextureBridge {
    /// Attaches a JNI global reference representing an Android `SurfaceTexture`.
    pub fn attach(&mut self, surface_texture_ref: u64) {
        self.surface_texture_ref = surface_texture_ref;
    }

    /// Detaches the JNI reference.
    pub fn detach(&mut self) {
        self.surface_texture_ref = 0;
    }

    /// Returns `true` when attached to a live `SurfaceTexture` global reference.
    pub const fn is_attached(&self) -> bool {
        self.surface_texture_ref != 0
    }

    /// Records a non-blocking `onFrameAvailable` notification from the Android binder/JNI thread.
    pub fn notify_frame_available(&mut self) {
        self.frames_signaled = self.frames_signaled.saturating_add(1);
    }
}

/// Android `MediaCodec` + `SurfaceTexture` / `AHardwareBuffer` backend adapter.
#[derive(Debug)]
pub struct MediaCodecBackend {
    core: NativeBackendCore,
    jni_bridge: JniSurfaceTextureBridge,
}

impl Default for MediaCodecBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaCodecBackend {
    /// Creates a new Android `MediaCodec` backend adapter.
    pub fn new() -> Self {
        Self {
            core: NativeBackendCore::new(32),
            jni_bridge: JniSurfaceTextureBridge::default(),
        }
    }

    /// Returns `true` when compiled for Android.
    pub const fn is_supported_on_host() -> bool {
        cfg!(target_os = "android")
    }

    /// Returns a shared reference to the JNI `SurfaceTexture` bridge state.
    pub fn jni_bridge(&self) -> &JniSurfaceTextureBridge {
        &self.jni_bridge
    }

    /// Returns a mutable reference to attach/detach or signal the JNI bridge.
    pub fn jni_bridge_mut(&mut self) -> &mut JniSurfaceTextureBridge {
        &mut self.jni_bridge
    }

    /// Drains queued commands destined for the Android `MediaCodec` / ExoPlayer worker.
    pub fn drain_commands(&self) -> Vec<BackendCommand> {
        self.core.commands.drain_now()
    }

    /// Publishes an `AHardwareBuffer` frame received via JNI / `AImageReader`.
    pub fn submit_hardware_buffer(
        &mut self,
        pts_ms: u64,
        duration_ms: u64,
        descriptor: AHardwareBufferDescriptor,
    ) -> Result<bool, NativeVideoError> {
        descriptor.validate()?;
        self.jni_bridge.notify_frame_available();
        Ok(self.core.publish_surface_frame(
            pts_ms,
            duration_ms,
            descriptor.width,
            descriptor.height,
            descriptor.into_handle(),
        ))
    }
}

impl NativeVideoBackend for MediaCodecBackend {
    fn target(&self) -> NativeVideoTarget {
        NativeVideoTarget::AndroidMediaCodec
    }

    fn surface_kind(&self) -> SurfaceKind {
        SurfaceKind::AHardwareBuffer
    }

    fn open(&mut self, source: NativeVideoSource) -> Result<(), NativeVideoError> {
        self.core.open(source)
    }

    fn play(&mut self) -> Result<(), NativeVideoError> {
        self.core.play()
    }

    fn pause(&mut self) -> Result<(), NativeVideoError> {
        self.core.pause()
    }

    fn seek_ms(&mut self, position_ms: u64) -> Result<(), NativeVideoError> {
        self.core.seek_ms(position_ms)
    }

    fn set_volume(&mut self, volume: f32) -> Result<(), NativeVideoError> {
        self.core.set_volume(volume)
    }

    fn set_muted(&mut self, muted: bool) -> Result<(), NativeVideoError> {
        self.core.set_muted(muted)
    }

    fn set_looping(&mut self, looping: bool) -> Result<(), NativeVideoError> {
        self.core.set_looping(looping)
    }

    fn stop(&mut self) -> Result<(), NativeVideoError> {
        self.core.stop()
    }

    fn poll_frame(&mut self) -> Option<NativeVideoFrame> {
        self.core.poll_frame()
    }

    fn snapshot(&self) -> PlaybackSnapshot {
        self.core.snapshot()
    }
}

/// Optional Android NDK `AHardwareBuffer` FFI boundary compiled only on Android
/// when the `android-jni` feature is enabled.
#[cfg(all(target_os = "android", feature = "android-jni"))]
pub mod ffi {
    use core::ffi::c_void;

    /// Opaque NDK `AHardwareBuffer*` pointer.
    pub type AHardwareBufferPtr = *mut c_void;

    #[link(name = "android")]
    extern "C" {
        /// Increments the reference count of an `AHardwareBuffer`.
        pub fn AHardwareBuffer_acquire(buffer: AHardwareBufferPtr);
        /// Decrements the reference count of an `AHardwareBuffer`.
        pub fn AHardwareBuffer_release(buffer: AHardwareBufferPtr);
    }
}
