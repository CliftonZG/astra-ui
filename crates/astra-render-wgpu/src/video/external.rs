//! Tier 1 zero-copy external GPU video texture descriptors for `astra-render-wgpu`.

use super::types::{VideoColorRange, VideoColorSpace, VideoPlaneFormat};

/// Provenance of a zero-copy Tier 1 external GPU video texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExternalTextureSource {
    /// macOS / iOS `CVPixelBuffer` backed by `IOSurface`.
    IoSurface,
    /// Windows Media Foundation `ID3D11Texture2D` / DXGI shared handle.
    D3d11SharedTexture,
    /// Linux VA-API / V4L2 `DMA-BUF` imported into Vulkan/wgpu.
    DmaBuf,
    /// Android `MediaCodec` `AHardwareBuffer` imported into Vulkan/wgpu.
    AHardwareBuffer,
    /// WebGPU `copy_external_image_to_texture` from `HTMLVideoElement` / `VideoFrame`.
    WebExternalImage,
    /// Caller-managed external texture.
    Custom,
}

/// Zero-copy external GPU video texture registered into [`super::VideoTexturePool`] by `surface_id`.
pub struct ExternalVideoTexture {
    /// Primary plane view (RGBA/BGRA texture or Y plane for bi-planar external NV12).
    pub primary_view: wgpu::TextureView,
    /// Optional secondary UV plane view for bi-planar external NV12 textures (e.g. `IOSurface`).
    pub secondary_uv_view: Option<wgpu::TextureView>,
    /// Optional owned primary `wgpu::Texture` kept alive while registered.
    pub owned_primary: Option<wgpu::Texture>,
    /// Optional owned secondary `wgpu::Texture` kept alive while registered.
    pub owned_secondary: Option<wgpu::Texture>,
    pub width: u32,
    pub height: u32,
    pub source: ExternalTextureSource,
    pub color_space: VideoColorSpace,
    pub color_range: VideoColorRange,
}

impl ExternalVideoTexture {
    /// Creates a single-plane external RGBA/BGRA texture descriptor from an owned `wgpu::Texture`.
    #[must_use]
    pub fn from_rgba_texture(
        texture: wgpu::Texture,
        width: u32,
        height: u32,
        source: ExternalTextureSource,
    ) -> Self {
        let primary_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            primary_view,
            secondary_uv_view: None,
            owned_primary: Some(texture),
            owned_secondary: None,
            width,
            height,
            source,
            color_space: VideoColorSpace::Bt709,
            color_range: VideoColorRange::Full,
        }
    }

    /// Creates a single-plane external RGBA/BGRA descriptor from a borrowed/imported `TextureView`.
    #[must_use]
    pub fn from_rgba_view(
        view: wgpu::TextureView,
        width: u32,
        height: u32,
        source: ExternalTextureSource,
    ) -> Self {
        Self {
            primary_view: view,
            secondary_uv_view: None,
            owned_primary: None,
            owned_secondary: None,
            width,
            height,
            source,
            color_space: VideoColorSpace::Bt709,
            color_range: VideoColorRange::Full,
        }
    }

    /// Creates a bi-planar external NV12 descriptor (`Y` + `UV` views) for zero-copy YUV frames.
    #[must_use]
    pub fn from_nv12_views(
        y_view: wgpu::TextureView,
        uv_view: wgpu::TextureView,
        width: u32,
        height: u32,
        source: ExternalTextureSource,
    ) -> Self {
        Self {
            primary_view: y_view,
            secondary_uv_view: Some(uv_view),
            owned_primary: None,
            owned_secondary: None,
            width,
            height,
            source,
            color_space: VideoColorSpace::Bt709,
            color_range: VideoColorRange::Limited,
        }
    }

    /// Returns the plane format implied by whether a secondary UV view is attached.
    #[must_use]
    pub const fn plane_format(&self) -> VideoPlaneFormat {
        if self.secondary_uv_view.is_some() {
            VideoPlaneFormat::Nv12
        } else {
            VideoPlaneFormat::Rgba8
        }
    }
}
