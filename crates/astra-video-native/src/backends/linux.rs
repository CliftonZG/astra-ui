//! Linux GStreamer & V4L2 M2M video decoder backend (`DMA-BUF` & DRM overlay contract).
//!
//! Compiles on Linux and macOS without requiring `libgstreamer` system packages
//! by default. Enable the `gstreamer-sys` Cargo feature when linking native
//! GStreamer pipelines.

use crate::backends::NativeBackendCore;
use crate::capabilities::{NativeVideoTarget, SurfaceKind};
use crate::types::{
    BackendCommand, NativeSurfaceHandle, NativeVideoBackend, NativeVideoError, NativeVideoFrame,
    NativeVideoSource, PlaybackSnapshot,
};

/// Selects between desktop GStreamer (`playbin3` / VA-API) and embedded V4L2 M2M pipelines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LinuxVideoPipelineKind {
    /// GStreamer pipeline exporting `DMA-BUF` memory via `appsink`.
    #[default]
    GStreamer,
    /// Embedded Linux V4L2 memory-to-memory hardware decoder targeting `DMA-BUF` or DRM overlay.
    V4l2M2m,
}

/// Configuration for embedded Linux V4L2 M2M hardware decoders (e.g. `/dev/video10`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct V4l2M2mConfig {
    /// V4L2 decoder device node path.
    pub device_path: String,
    /// Whether to scan out decoded frames directly onto a DRM/KMS overlay plane.
    pub prefer_drm_overlay: bool,
    /// Number of capture buffers requested from the V4L2 queue.
    pub capture_buffers: u32,
}

impl Default for V4l2M2mConfig {
    fn default() -> Self {
        Self {
            device_path: "/dev/video10".to_string(),
            prefer_drm_overlay: true,
            capture_buffers: 4,
        }
    }
}

/// DRM FourCC pixel format codes for Linux `DMA-BUF` and DRM/KMS overlays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DrmFourcc {
    /// `DRM_FORMAT_NV12`.
    Nv12,
    /// `DRM_FORMAT_YUV420` (I420).
    Yuv420,
    /// `DRM_FORMAT_XRGB8888`.
    Xrgb8888,
}

impl DrmFourcc {
    /// Returns the little-endian DRM FourCC code.
    pub const fn code(self) -> u32 {
        match self {
            Self::Nv12 => u32::from_le_bytes(*b"NV12"),
            Self::Yuv420 => u32::from_le_bytes(*b"YU12"),
            Self::Xrgb8888 => u32::from_le_bytes(*b"XR24"),
        }
    }
}

/// Metadata for a Linux `DMA-BUF` prime file descriptor exported by GStreamer or V4L2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaBufDescriptor {
    /// Exported `DMA-BUF` file descriptor (`>= 0`).
    pub fd: i32,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// DRM FourCC pixel format.
    pub fourcc: DrmFourcc,
    /// DRM format modifier (`0` = `DRM_FORMAT_MOD_LINEAR`).
    pub modifier: u64,
    /// Row stride of plane 0 in bytes.
    pub stride: u32,
}

impl DmaBufDescriptor {
    /// Validates that `fd >= 0` and geometry/stride are non-zero.
    pub fn validate(&self) -> Result<(), NativeVideoError> {
        if self.fd < 0 || self.width == 0 || self.height == 0 || self.stride == 0 {
            return Err(NativeVideoError::PipelineError(
                "DmaBufDescriptor requires fd >= 0 and non-zero width, height, and stride"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// Converts this descriptor into a [`NativeSurfaceHandle::DmaBuf`].
    pub fn into_handle(self) -> NativeSurfaceHandle {
        NativeSurfaceHandle::DmaBuf {
            fd: self.fd,
            width: self.width,
            height: self.height,
            drm_fourcc: self.fourcc.code(),
            modifier: self.modifier,
            stride: self.stride,
        }
    }
}

/// Metadata for a direct DRM/KMS hardware overlay plane frame on embedded Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrmOverlayDescriptor {
    /// DRM plane object ID.
    pub plane_id: u32,
    /// DRM CRTC object ID.
    pub crtc_id: u32,
    /// DRM framebuffer ID bound for scanout.
    pub fb_id: u32,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
}

impl DrmOverlayDescriptor {
    /// Validates that plane, CRTC, framebuffer, and geometry are non-zero.
    pub fn validate(&self) -> Result<(), NativeVideoError> {
        if self.plane_id == 0
            || self.crtc_id == 0
            || self.fb_id == 0
            || self.width == 0
            || self.height == 0
        {
            return Err(NativeVideoError::PipelineError(
                "DrmOverlayDescriptor requires non-zero plane_id, crtc_id, fb_id, width, and height"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// Converts this descriptor into a [`NativeSurfaceHandle::DrmOverlay`].
    pub fn into_handle(self) -> NativeSurfaceHandle {
        NativeSurfaceHandle::DrmOverlay {
            plane_id: self.plane_id,
            crtc_id: self.crtc_id,
            fb_id: self.fb_id,
            width: self.width,
            height: self.height,
        }
    }
}

/// Optional RAII owner for an exported `DMA-BUF` file descriptor.
///
/// When `owned` is `true` on Linux, dropping the guard closes the descriptor via
/// libc `close(2)`. On non-Linux hosts or when `owned` is `false`, drop is a no-op.
#[derive(Debug)]
pub struct DmaBufGuard {
    fd: i32,
    owned: bool,
}

impl DmaBufGuard {
    /// Wraps a borrowed `DMA-BUF` file descriptor without taking ownership.
    pub const fn borrowed(fd: i32) -> Self {
        Self { fd, owned: false }
    }

    /// Wraps an owned `DMA-BUF` file descriptor that will be closed on drop (Linux only).
    ///
    /// # Safety
    /// On Linux, `fd` must be a valid, uniquely owned open file descriptor.
    pub const unsafe fn from_owned_fd(fd: i32) -> Self {
        Self { fd, owned: true }
    }

    /// Returns the underlying raw file descriptor.
    pub const fn raw_fd(&self) -> i32 {
        self.fd
    }
}

impl Drop for DmaBufGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        if self.owned && self.fd >= 0 {
            extern "C" {
                fn close(fd: i32) -> i32;
            }
            // SAFETY: `self.fd` was transferred to `DmaBufGuard::from_owned_fd`
            // as a uniquely owned valid file descriptor and is closed once here.
            let _ = unsafe { close(self.fd) };
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = self.owned;
        }
    }
}

/// Linux GStreamer / V4L2 M2M video decoder backend adapter.
#[derive(Debug)]
pub struct GStreamerBackend {
    core: NativeBackendCore,
    pipeline_kind: LinuxVideoPipelineKind,
    v4l2_config: Option<V4l2M2mConfig>,
}

impl Default for GStreamerBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl GStreamerBackend {
    /// Creates a desktop Linux GStreamer backend exporting `DMA-BUF` surfaces.
    pub fn new() -> Self {
        Self {
            core: NativeBackendCore::new(32),
            pipeline_kind: LinuxVideoPipelineKind::GStreamer,
            v4l2_config: None,
        }
    }

    /// Creates an embedded Linux V4L2 M2M backend with optional DRM overlay scanout.
    pub fn new_v4l2_m2m(config: V4l2M2mConfig) -> Self {
        Self {
            core: NativeBackendCore::new(32),
            pipeline_kind: LinuxVideoPipelineKind::V4l2M2m,
            v4l2_config: Some(config),
        }
    }

    /// Returns `true` when compiled for Linux.
    pub const fn is_supported_on_host() -> bool {
        cfg!(target_os = "linux")
    }

    /// Returns the configured Linux pipeline mode (`GStreamer` or `V4l2M2m`).
    pub const fn pipeline_kind(&self) -> LinuxVideoPipelineKind {
        self.pipeline_kind
    }

    /// Returns the V4L2 M2M configuration when running in embedded V4L2 mode.
    pub fn v4l2_config(&self) -> Option<&V4l2M2mConfig> {
        self.v4l2_config.as_ref()
    }

    /// Drains queued pipeline commands for the GStreamer bus / V4L2 worker thread.
    pub fn drain_commands(&self) -> Vec<BackendCommand> {
        self.core.commands.drain_now()
    }

    /// Publishes a `DMA-BUF` frame into the non-blocking coalescing mailbox.
    pub fn submit_dma_buf(
        &mut self,
        pts_ms: u64,
        duration_ms: u64,
        descriptor: DmaBufDescriptor,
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

    /// Publishes a direct DRM/KMS hardware overlay frame into the coalescing mailbox.
    pub fn submit_drm_overlay(
        &mut self,
        pts_ms: u64,
        duration_ms: u64,
        descriptor: DrmOverlayDescriptor,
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

impl NativeVideoBackend for GStreamerBackend {
    fn target(&self) -> NativeVideoTarget {
        match self.pipeline_kind {
            LinuxVideoPipelineKind::GStreamer => NativeVideoTarget::LinuxGStreamer,
            LinuxVideoPipelineKind::V4l2M2m => NativeVideoTarget::LinuxV4l2M2m,
        }
    }

    fn surface_kind(&self) -> SurfaceKind {
        match (&self.pipeline_kind, &self.v4l2_config) {
            (LinuxVideoPipelineKind::V4l2M2m, Some(cfg)) if cfg.prefer_drm_overlay => {
                SurfaceKind::DrmOverlay
            }
            _ => SurfaceKind::DmaBuf,
        }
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
