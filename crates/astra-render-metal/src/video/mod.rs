//! Direct native Metal video presentation pipeline (`shaders/video_yuv.metal`) and
//! zero-copy `IOSurface` / `CVPixelBuffer` plane binding hook.
//!
//! Cross-platform geometry, UV aspect-fit math, and plane descriptors compile on all targets
//! (including Linux CI); Metal API calls are gated behind `#[cfg(any(target_os = "macos", target_os = "ios"))]`.

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod drain;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native;

use astra_render::Rect;

/// MSL source for the planar YUV (`NV12` / `I420`) and RGBA/external video shader.
pub const VIDEO_YUV_MSL: &str = include_str!("../shaders/video_yuv.metal");

/// Aspect-ratio fitting mode for Metal video quads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum MetalVideoFit {
    /// Preserve aspect ratio inside the rect with letterbox/pillarbox bars.
    #[default]
    Contain,
    /// Preserve aspect ratio and crop excess edges to fill the rect.
    Cover,
    /// Stretch the video to fill the rect without preserving aspect ratio.
    Fill,
}

/// YUV-to-RGB color matrix standard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum MetalVideoColorSpace {
    /// ITU-R BT.709 (HD / UHD default).
    #[default]
    Bt709,
    /// ITU-R BT.601 (SD / legacy camera feeds).
    Bt601,
}

impl MetalVideoColorSpace {
    /// Encodes the color space for `params[2]` (`0.0` = BT.709, `1.0` = BT.601).
    #[must_use]
    pub const fn shader_code(self) -> f32 {
        match self {
            Self::Bt709 => 0.0,
            Self::Bt601 => 1.0,
        }
    }
}

/// YUV sample value range.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum MetalVideoColorRange {
    /// Studio / video range (`Y` in `[16, 235]`, `Cb/Cr` in `[16, 240]`).
    #[default]
    Limited,
    /// Full `[0, 255]` range.
    Full,
}

impl MetalVideoColorRange {
    /// Encodes the range for `params[3]` (`0.0` = Limited, `1.0` = Full).
    #[must_use]
    pub const fn shader_code(self) -> f32 {
        match self {
            Self::Limited => 0.0,
            Self::Full => 1.0,
        }
    }
}

/// Plane layout of a Metal video surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MetalVideoPlaneFormat {
    /// Bi-planar 4:2:0 YUV (`R8Unorm` Y + `RG8Unorm` interleaved UV).
    Nv12,
    /// Tri-planar 4:2:0 YUV (`R8Unorm` Y + `R8Unorm` U + `R8Unorm` V).
    I420,
    /// Single-plane RGBA/BGRA texture.
    Rgba8,
}

/// Cross-platform descriptor for a single `CVPixelBuffer` / `IOSurface` plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CvPixelBufferPlaneDesc {
    pub plane_index: u64,
    pub width: u32,
    pub height: u32,
}

impl CvPixelBufferPlaneDesc {
    /// Returns the standard `(Y, UV)` plane descriptors for a bi-planar NV12 `CVPixelBuffer`.
    #[must_use]
    pub const fn nv12_planes(width: u32, height: u32) -> (Self, Self) {
        let y = Self {
            plane_index: 0,
            width,
            height,
        };
        let uv = Self {
            plane_index: 1,
            width: width.div_ceil(2),
            height: height.div_ceil(2),
        };
        (y, uv)
    }
}

/// Instanced rounded-video vertex layout matching `shaders/video_yuv.metal` (56 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetalVideoVertex {
    /// `[x0, y0, x1, y1]` in clip-space NDC (top-left to bottom-right).
    pub rect_ndc: [f32; 4],
    /// `[u0, v0, u1, v1]` video texture UV bounds.
    pub uv_rect: [f32; 4],
    pub half_size: [f32; 2],
    /// `(radius, opacity, color_space_code, color_range_code)`.
    pub params: [f32; 4],
}

/// Computes `[u0, v0, u1, v1]` for `fit` given target rect and video frame dimensions.
#[must_use]
pub fn compute_metal_video_uv(
    rect_w: f32,
    rect_h: f32,
    video_w: u32,
    video_h: u32,
    fit: MetalVideoFit,
) -> [f32; 4] {
    if fit == MetalVideoFit::Fill
        || rect_w <= 0.0
        || rect_h <= 0.0
        || video_w == 0
        || video_h == 0
    {
        return [0.0, 0.0, 1.0, 1.0];
    }

    let rect_aspect = rect_w / rect_h;
    let video_aspect = (video_w as f32) / (video_h as f32);
    if (rect_aspect - video_aspect).abs() <= 1e-4 {
        return [0.0, 0.0, 1.0, 1.0];
    }

    match fit {
        MetalVideoFit::Fill => [0.0, 0.0, 1.0, 1.0],
        MetalVideoFit::Cover => {
            if video_aspect > rect_aspect {
                let margin = (1.0 - rect_aspect / video_aspect) * 0.5;
                [margin, 0.0, 1.0 - margin, 1.0]
            } else {
                let margin = (1.0 - video_aspect / rect_aspect) * 0.5;
                [0.0, margin, 1.0, 1.0 - margin]
            }
        }
        MetalVideoFit::Contain => {
            if video_aspect > rect_aspect {
                let pad = (video_aspect / rect_aspect - 1.0) * 0.5;
                [0.0, -pad, 1.0, 1.0 + pad]
            } else {
                let pad = (rect_aspect / video_aspect - 1.0) * 0.5;
                [-pad, 0.0, 1.0 + pad, 1.0]
            }
        }
    }
}

/// Builds a [`MetalVideoVertex`] instance for `rect` inside a `surface_w x surface_h` viewport.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn build_metal_video_instance(
    rect: Rect,
    surface_w: f32,
    surface_h: f32,
    video_w: u32,
    video_h: u32,
    radius: f32,
    fit: MetalVideoFit,
    opacity: f32,
    color_space: MetalVideoColorSpace,
    color_range: MetalVideoColorRange,
) -> Option<MetalVideoVertex> {
    if rect.width <= 0.0 || rect.height <= 0.0 || surface_w <= 0.0 || surface_h <= 0.0 {
        return None;
    }
    let x0 = (rect.x / surface_w) * 2.0 - 1.0;
    let x1 = ((rect.x + rect.width) / surface_w) * 2.0 - 1.0;
    let y0 = 1.0 - (rect.y / surface_h) * 2.0;
    let y1 = 1.0 - ((rect.y + rect.height) / surface_h) * 2.0;
    Some(MetalVideoVertex {
        rect_ndc: [x0, y0, x1, y1],
        uv_rect: compute_metal_video_uv(rect.width, rect.height, video_w, video_h, fit),
        half_size: [rect.width * 0.5, rect.height * 0.5],
        params: [
            radius.max(0.0),
            opacity.clamp(0.0, 1.0),
            color_space.shader_code(),
            color_range.shader_code(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metal_video_vertex_size_and_msl_entry_points() {
        assert_eq!(std::mem::size_of::<MetalVideoVertex>(), 56);
        assert!(VIDEO_YUV_MSL.contains("vs_video"));
        assert!(VIDEO_YUV_MSL.contains("fs_video_nv12"));
        assert!(VIDEO_YUV_MSL.contains("fs_video_i420"));
        assert!(VIDEO_YUV_MSL.contains("fs_video_rgba"));
    }

    #[test]
    fn metal_video_uv_fit_and_instance_builder() {
        let uv_cover = compute_metal_video_uv(200.0, 200.0, 1600, 900, MetalVideoFit::Cover);
        assert!((uv_cover[0] - 0.21875).abs() < 1e-5);
        assert!((uv_cover[2] - 0.78125).abs() < 1e-5);

        let uv_contain = compute_metal_video_uv(200.0, 200.0, 2000, 1000, MetalVideoFit::Contain);
        assert!((uv_contain[1] + 0.5).abs() < 1e-5);
        assert!((uv_contain[3] - 1.5).abs() < 1e-5);

        let inst = build_metal_video_instance(
            Rect::new(0.0, 0.0, 400.0, 300.0),
            800.0,
            600.0,
            1920,
            1080,
            12.0,
            MetalVideoFit::Fill,
            0.9,
            MetalVideoColorSpace::Bt709,
            MetalVideoColorRange::Limited,
        )
        .expect("valid video instance");
        assert_eq!(inst.rect_ndc, [-1.0, 1.0, 0.0, 0.0]);
        assert_eq!(inst.uv_rect, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(inst.params, [12.0, 0.9, 0.0, 0.0]);

        let (y_desc, uv_desc) = CvPixelBufferPlaneDesc::nv12_planes(1920, 1080);
        assert_eq!((y_desc.plane_index, y_desc.width, y_desc.height), (0, 1920, 1080));
        assert_eq!((uv_desc.plane_index, uv_desc.width, uv_desc.height), (1, 960, 540));
    }
}
