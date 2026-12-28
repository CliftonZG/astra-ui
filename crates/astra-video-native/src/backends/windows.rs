//! Windows Media Foundation video decoder backend (`IMFMediaEngine` -> DXGI shared surface).
//!
//! Compiles on all platforms without requiring Windows SDK libraries so CI on
//! Linux and macOS validates the DXGI surface contract and command queue.

use crate::backends::NativeBackendCore;
use crate::capabilities::{NativeVideoTarget, SurfaceKind};
use crate::types::{
    BackendCommand, NativeSurfaceHandle, NativeVideoBackend, NativeVideoError, NativeVideoFrame,
    NativeVideoSource, PlaybackSnapshot,
};

/// `DXGI_FORMAT` values relevant to Media Foundation hardware video decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DxgiFormat {
    /// `DXGI_FORMAT_NV12` (103) — native 8-bit 4:2:0 hardware decode output.
    Nv12,
    /// `DXGI_FORMAT_P010` (104) — 10-bit HDR 4:2:0 hardware decode output.
    P010,
    /// `DXGI_FORMAT_B8G8R8A8_UNORM` (87) — video-processor converted BGRA output.
    B8G8R8A8Unorm,
}

impl DxgiFormat {
    /// Returns the numeric Win32 `DXGI_FORMAT` enum value.
    pub const fn raw(self) -> u32 {
        match self {
            Self::Nv12 => 103,
            Self::P010 => 104,
            Self::B8G8R8A8Unorm => 87,
        }
    }
}

/// Zero-copy DXGI shared texture handle exported from `IMFMediaEngine` / D3D11VA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DxgiSurfaceDescriptor {
    /// Shared NT handle (`HANDLE` encoded as `u64`).
    pub shared_handle: u64,
    /// Surface width in pixels.
    pub width: u32,
    /// Surface height in pixels.
    pub height: u32,
    /// Underlying DXGI surface pixel format.
    pub format: DxgiFormat,
}

impl DxgiSurfaceDescriptor {
    /// Validates that the shared handle and surface dimensions are non-zero.
    pub fn validate(&self) -> Result<(), NativeVideoError> {
        if self.shared_handle == 0 || self.width == 0 || self.height == 0 {
            return Err(NativeVideoError::PipelineError(
                "DxgiSurfaceDescriptor requires non-zero shared_handle, width, and height"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// Converts this descriptor into a [`NativeSurfaceHandle::DxgiSharedHandle`].
    pub fn into_handle(self) -> NativeSurfaceHandle {
        NativeSurfaceHandle::DxgiSharedHandle {
            handle: self.shared_handle,
            width: self.width,
            height: self.height,
            dxgi_format: self.format.raw(),
        }
    }
}

/// Windows Media Foundation (`IMFMediaEngine`) video backend adapter.
///
/// Manages playback commands and coalesced DXGI shared-texture frame delivery
/// without blocking the UI thread on D3D11/DXVA video-processor transfers.
#[derive(Debug)]
pub struct MediaFoundationBackend {
    core: NativeBackendCore,
    preferred_format: DxgiFormat,
    d3d11_device_luid: Option<u64>,
}

impl Default for MediaFoundationBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaFoundationBackend {
    /// Creates a new Windows Media Foundation backend configured for NV12 DXGI output.
    pub fn new() -> Self {
        Self {
            core: NativeBackendCore::new(32),
            preferred_format: DxgiFormat::Nv12,
            d3d11_device_luid: None,
        }
    }

    /// Returns `true` when compiled for Windows.
    pub const fn is_supported_on_host() -> bool {
        cfg!(target_os = "windows")
    }

    /// Binds the D3D11 adapter LUID used for zero-copy DXGI handle sharing.
    pub fn set_d3d11_device_luid(&mut self, luid: u64) {
        self.d3d11_device_luid = Some(luid);
    }

    /// Returns the configured D3D11 adapter LUID, if any.
    pub const fn d3d11_device_luid(&self) -> Option<u64> {
        self.d3d11_device_luid
    }

    /// Returns the preferred DXGI pixel format for `TransferVideoFrame`.
    pub const fn preferred_format(&self) -> DxgiFormat {
        self.preferred_format
    }

    /// Updates the preferred DXGI output format.
    pub fn set_preferred_format(&mut self, format: DxgiFormat) {
        self.preferred_format = format;
    }

    /// Drains queued commands for the Media Foundation STA/MTA worker thread.
    pub fn drain_commands(&self) -> Vec<BackendCommand> {
        self.core.commands.drain_now()
    }

    /// Publishes a DXGI shared-surface frame into the coalescing frame mailbox.
    pub fn submit_dxgi_surface(
        &mut self,
        pts_ms: u64,
        duration_ms: u64,
        descriptor: DxgiSurfaceDescriptor,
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

impl NativeVideoBackend for MediaFoundationBackend {
    fn target(&self) -> NativeVideoTarget {
        NativeVideoTarget::WindowsMediaFoundation
    }

    fn surface_kind(&self) -> SurfaceKind {
        SurfaceKind::DxgiSharedHandle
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
