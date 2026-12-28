//! Apple AVFoundation video decoder backend (`AVPlayer` / `AVPlayerItemVideoOutput` -> `IOSurface`).
//!
//! The state machine, command queue, and `CVPixelBuffer` -> `IOSurface` surface
//! contract compile on all platforms (including Linux CI) without linking Apple
//! frameworks by default. Enable the `avfoundation` Cargo feature on macOS/iOS
//! to activate the narrow CoreVideo / IOSurface FFI boundary.

use crate::backends::NativeBackendCore;
use crate::capabilities::{NativeVideoTarget, SurfaceKind};
use crate::types::{
    BackendCommand, NativeSurfaceHandle, NativeVideoBackend, NativeVideoError, NativeVideoFrame,
    NativeVideoSource, PlaybackSnapshot,
};

/// CoreVideo `OSType` pixel format constants used with `AVPlayerItemVideoOutput`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CvPixelBufferFormat {
    /// Bi-planar 4:2:0 video-range YCbCr (`kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange`).
    Nv12BiPlanar420v,
    /// Bi-planar 4:2:0 full-range YCbCr (`kCVPixelFormatType_420YpCbCr8BiPlanarFullRange`).
    Nv12BiPlanar420f,
    /// 32-bit BGRA (`kCVPixelFormatType_32BGRA`).
    Bgra32,
}

impl CvPixelBufferFormat {
    /// Returns the Apple FourCC / `OSType` numeric code.
    pub const fn os_type(self) -> u32 {
        match self {
            Self::Nv12BiPlanar420v => u32::from_be_bytes(*b"420v"),
            Self::Nv12BiPlanar420f => u32::from_be_bytes(*b"420f"),
            Self::Bgra32 => u32::from_be_bytes(*b"BGRA"),
        }
    }
}

/// Zero-copy `IOSurface` handle metadata extracted from a `CVPixelBuffer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IoSurfaceDescriptor {
    /// Global `IOSurfaceID` returned by `IOSurfaceGetID`.
    pub io_surface_id: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// CoreVideo pixel format of the backing `CVPixelBuffer`.
    pub pixel_format: CvPixelBufferFormat,
}

impl IoSurfaceDescriptor {
    /// Validates that the descriptor refers to a non-zero `IOSurface` and geometry.
    pub fn validate(&self) -> Result<(), NativeVideoError> {
        if self.io_surface_id == 0 || self.width == 0 || self.height == 0 {
            return Err(NativeVideoError::PipelineError(
                "IOSurfaceDescriptor requires non-zero io_surface_id, width, and height"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// Converts this descriptor into a [`NativeSurfaceHandle::IOSurface`].
    pub fn into_handle(self) -> NativeSurfaceHandle {
        NativeSurfaceHandle::IOSurface {
            io_surface_id: self.io_surface_id,
            width: self.width,
            height: self.height,
            pixel_format: self.pixel_format.os_type(),
        }
    }
}

/// macOS / iOS AVFoundation decoder backend adapter.
///
/// Bridges `AVPlayer` + `AVPlayerItemVideoOutput` callbacks into Astra's
/// non-blocking [`CoalescingFrameMailbox`](crate::CoalescingFrameMailbox) using
/// zero-copy `IOSurface` handles.
#[derive(Debug)]
pub struct AvFoundationBackend {
    core: NativeBackendCore,
    preferred_format: CvPixelBufferFormat,
    hardware_accelerated: bool,
}

impl Default for AvFoundationBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl AvFoundationBackend {
    /// Creates a new `AVFoundation` backend configured for bi-planar NV12 `IOSurface` output.
    pub fn new() -> Self {
        Self {
            core: NativeBackendCore::new(32),
            preferred_format: CvPixelBufferFormat::Nv12BiPlanar420v,
            hardware_accelerated: Self::is_supported_on_host(),
        }
    }

    /// Returns `true` when compiled for macOS or iOS.
    pub const fn is_supported_on_host() -> bool {
        cfg!(any(target_os = "macos", target_os = "ios"))
    }

    /// Returns the preferred CoreVideo pixel buffer format requested from `AVPlayerItemVideoOutput`.
    pub const fn preferred_format(&self) -> CvPixelBufferFormat {
        self.preferred_format
    }

    /// Sets the preferred CoreVideo pixel format for subsequent video outputs.
    pub fn set_preferred_format(&mut self, format: CvPixelBufferFormat) {
        self.preferred_format = format;
    }

    /// Returns whether VideoToolbox hardware decode is available on this host.
    pub const fn is_hardware_accelerated(&self) -> bool {
        self.hardware_accelerated
    }

    /// Drains pending pipeline commands destined for the Objective-C `AVPlayer` dispatch queue.
    pub fn drain_commands(&self) -> Vec<BackendCommand> {
        self.core.commands.drain_now()
    }

    /// Publishes a decoded `CVPixelBuffer` -> `IOSurface` frame into the non-blocking mailbox.
    ///
    /// Returns `Ok(true)` if an older unread frame was coalesced (dropped).
    pub fn submit_io_surface(
        &mut self,
        pts_ms: u64,
        duration_ms: u64,
        descriptor: IoSurfaceDescriptor,
    ) -> Result<bool, NativeVideoError> {
        descriptor.validate()?;
        Ok(self.core.publish_surface_frame(
            pts_ms,
            duration_ms,
            descriptor.width,
            descriptor.height,
            descriptor.into_handle(),
        ))
    }
}

impl NativeVideoBackend for AvFoundationBackend {
    fn target(&self) -> NativeVideoTarget {
        NativeVideoTarget::AppleAvFoundation
    }

    fn surface_kind(&self) -> SurfaceKind {
        SurfaceKind::IOSurface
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

/// Optional CoreVideo / IOSurface FFI bridge compiled only on Apple targets when
/// the `avfoundation` feature is explicitly enabled.
#[cfg(all(any(target_os = "macos", target_os = "ios"), feature = "avfoundation"))]
pub mod ffi {
    use core::ffi::c_void;

    use super::{CvPixelBufferFormat, IoSurfaceDescriptor};

    /// Opaque CoreVideo `CVPixelBufferRef`.
    pub type CvPixelBufferRef = *mut c_void;
    /// Opaque `IOSurfaceRef`.
    pub type IoSurfaceRef = *mut c_void;

    #[link(name = "CoreVideo", kind = "framework")]
    extern "C" {
        fn CVPixelBufferGetIOSurface(pixel_buffer: CvPixelBufferRef) -> IoSurfaceRef;
        fn CVPixelBufferGetWidth(pixel_buffer: CvPixelBufferRef) -> usize;
        fn CVPixelBufferGetHeight(pixel_buffer: CvPixelBufferRef) -> usize;
        fn CVPixelBufferRetain(pixel_buffer: CvPixelBufferRef) -> CvPixelBufferRef;
        fn CVPixelBufferRelease(pixel_buffer: CvPixelBufferRef);
    }

    #[link(name = "IOSurface", kind = "framework")]
    extern "C" {
        fn IOSurfaceGetID(buffer: IoSurfaceRef) -> u32;
    }

    /// Safe RAII wrapper around a retained `CVPixelBufferRef`.
    pub struct RetainedPixelBuffer {
        raw: CvPixelBufferRef,
    }

    impl RetainedPixelBuffer {
        /// Retains a non-null `CVPixelBufferRef`.
        ///
        /// # Safety
        /// `raw` must be a valid CoreVideo `CVPixelBufferRef` pointer.
        pub unsafe fn retain(raw: CvPixelBufferRef) -> Option<Self> {
            if raw.is_null() {
                return None;
            }
            // SAFETY: caller guarantees `raw` is a valid CVPixelBufferRef.
            let retained = unsafe { CVPixelBufferRetain(raw) };
            (!retained.is_null()).then_some(Self { raw: retained })
        }

        /// Extracts an [`IoSurfaceDescriptor`] if the pixel buffer is IOSurface-backed.
        pub fn io_surface_descriptor(
            &self,
            pixel_format: CvPixelBufferFormat,
        ) -> Option<IoSurfaceDescriptor> {
            // SAFETY: `self.raw` is a valid retained CVPixelBufferRef.
            let surface = unsafe { CVPixelBufferGetIOSurface(self.raw) };
            if surface.is_null() {
                return None;
            }
            // SAFETY: `surface` is non-null and owned for the lifetime of `self.raw`.
            let io_surface_id = unsafe { IOSurfaceGetID(surface) };
            let width = unsafe { CVPixelBufferGetWidth(self.raw) } as u32;
            let height = unsafe { CVPixelBufferGetHeight(self.raw) } as u32;
            Some(IoSurfaceDescriptor {
                io_surface_id,
                width,
                height,
                pixel_format,
            })
        }
    }

    impl Drop for RetainedPixelBuffer {
        fn drop(&mut self) {
            if !self.raw.is_null() {
                // SAFETY: `self.raw` was retained in `RetainedPixelBuffer::retain`.
                unsafe { CVPixelBufferRelease(self.raw) };
            }
        }
    }
}
