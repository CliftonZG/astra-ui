//! Web video decoder backend (`HTMLVideoElement` / WebCodecs `VideoFrame` -> WebGPU external image).
//!
//! Compiles on native desktop/CI targets without `wasm-bindgen` so the external
//! image handle contract and playback state machine stay tested everywhere.

use crate::backends::NativeBackendCore;
use crate::capabilities::{NativeVideoTarget, SurfaceKind};
use crate::types::{
    BackendCommand, NativeSurfaceHandle, NativeVideoBackend, NativeVideoError, NativeVideoFrame,
    NativeVideoSource, PlaybackSnapshot,
};

/// Selects between DOM `<video>` (`HTMLVideoElement`) and WebCodecs `VideoFrame`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WebVideoMode {
    /// Browser-managed `<video>` element imported via `copyExternalImageToTexture`.
    #[default]
    HtmlVideoElement,
    /// Low-level WebCodecs `VideoDecoder` producing `VideoFrame` objects for WebGPU.
    WebCodecsVideoFrame,
}

/// Descriptor for a WebGPU external image import (`HTMLVideoElement` or `VideoFrame`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WebExternalImageDescriptor {
    /// Registry handle identifying the JS `HTMLVideoElement` or `VideoFrame`.
    pub element_id: u64,
    /// Source video width in pixels.
    pub width: u32,
    /// Source video height in pixels.
    pub height: u32,
    /// Whether the source should be flipped vertically during WebGPU copy.
    pub flip_y: bool,
}

impl WebExternalImageDescriptor {
    /// Validates that the element registry ID and dimensions are non-zero.
    pub fn validate(&self) -> Result<(), NativeVideoError> {
        if self.element_id == 0 || self.width == 0 || self.height == 0 {
            return Err(NativeVideoError::PipelineError(
                "WebExternalImageDescriptor requires non-zero element_id, width, and height"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// Converts this descriptor into a [`NativeSurfaceHandle::WebVideoElement`].
    pub fn into_handle(self) -> NativeSurfaceHandle {
        NativeSurfaceHandle::WebVideoElement {
            element_id: self.element_id,
            width: self.width,
            height: self.height,
        }
    }
}

/// Web `HTMLVideoElement` / WebCodecs backend adapter targeting WebGPU external textures.
#[derive(Debug)]
pub struct WebVideoBackend {
    core: NativeBackendCore,
    mode: WebVideoMode,
}

impl Default for WebVideoBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl WebVideoBackend {
    /// Creates a new Web video backend defaulting to `HTMLVideoElement` mode.
    pub fn new() -> Self {
        Self::with_mode(WebVideoMode::HtmlVideoElement)
    }

    /// Creates a new Web video backend with an explicit [`WebVideoMode`].
    pub fn with_mode(mode: WebVideoMode) -> Self {
        Self {
            core: NativeBackendCore::new(32),
            mode,
        }
    }

    /// Returns `true` when compiled for `wasm32`.
    pub const fn is_supported_on_host() -> bool {
        cfg!(target_arch = "wasm32")
    }

    /// Returns the active [`WebVideoMode`].
    pub const fn mode(&self) -> WebVideoMode {
        self.mode
    }

    /// Drains queued commands for the JS/WASM `HTMLVideoElement` or WebCodecs driver.
    pub fn drain_commands(&self) -> Vec<BackendCommand> {
        self.core.commands.drain_now()
    }

    /// Publishes an external image descriptor from `requestVideoFrameCallback` or WebCodecs.
    pub fn submit_external_image(
        &mut self,
        pts_ms: u64,
        duration_ms: u64,
        descriptor: WebExternalImageDescriptor,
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

impl NativeVideoBackend for WebVideoBackend {
    fn target(&self) -> NativeVideoTarget {
        NativeVideoTarget::WebVideo
    }

    fn surface_kind(&self) -> SurfaceKind {
        SurfaceKind::WebVideoElement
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
