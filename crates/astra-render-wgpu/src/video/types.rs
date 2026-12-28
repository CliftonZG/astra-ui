//! Shared video vertex layout, color-space enums, and aspect-fit UV math for `astra-render-wgpu`.

use astra_render::Rect;
use bytemuck::{Pod, Zeroable};

/// WGSL source for the planar YUV (`NV12`/`I420`) and RGBA/external video shader.
pub const VIDEO_YUV_WGSL: &str = include_str!("../shaders/video_yuv.wgsl");

/// Aspect-ratio fitting mode for video presentation inside a target viewport rect.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum VideoFit {
    /// Preserve aspect ratio inside the rect with letterbox/pillarbox bars.
    #[default]
    Contain,
    /// Preserve aspect ratio and crop excess edges so the rect is completely filled.
    Cover,
    /// Stretch the video to fill the rect without preserving aspect ratio.
    Fill,
}

/// YUV-to-RGB color matrix standard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum VideoColorSpace {
    /// ITU-R BT.709 (standard for HD / UHD video).
    #[default]
    Bt709,
    /// ITU-R BT.601 (standard for SD video and legacy camera feeds).
    Bt601,
}

impl VideoColorSpace {
    /// Encodes the color space for the shader `params.z` channel (`0.0` = BT.709, `1.0` = BT.601).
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
pub enum VideoColorRange {
    /// Studio / broadcast range (`Y` in `[16, 235]`, `Cb/Cr` in `[16, 240]`).
    #[default]
    Limited,
    /// Full `[0, 255]` range (JPEG / screen capture / full-range codecs).
    Full,
}

impl VideoColorRange {
    /// Encodes the range for the shader `params.w` channel (`0.0` = Limited, `1.0` = Full).
    #[must_use]
    pub const fn shader_code(self) -> f32 {
        match self {
            Self::Limited => 0.0,
            Self::Full => 1.0,
        }
    }
}

/// GPU plane layout stored in [`super::VideoTexturePool`] for a video surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoPlaneFormat {
    /// Bi-planar 4:2:0 YUV (`R8Unorm` luma + half-res `Rg8Unorm` interleaved chroma).
    Nv12,
    /// Tri-planar 4:2:0 YUV (`R8Unorm` Y + half-res `R8Unorm` U + half-res `R8Unorm` V).
    I420,
    /// Single-plane `Rgba8UnormSrgb` or external RGBA/BGRA GPU texture.
    Rgba8,
}

/// UV bounds mapped across a video quad's corners (`(u0, v0)` top-left to `(u1, v1)` bottom-right).
///
/// For [`VideoFit::Contain`], values may extend below `0.0` or above `1.0` so the fragment shader
/// renders crisp letterbox/pillarbox bars inside the rounded-rect clip mask.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoUvRect {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
}

impl Default for VideoUvRect {
    fn default() -> Self {
        Self {
            u0: 0.0,
            v0: 0.0,
            u1: 1.0,
            v1: 1.0,
        }
    }
}

/// Computes the texture UV rectangle for `fit` given target `rect_w x rect_h` and `video_w x video_h`.
#[must_use]
pub fn compute_video_uv_fit(
    rect_w: f32,
    rect_h: f32,
    video_w: u32,
    video_h: u32,
    fit: VideoFit,
) -> VideoUvRect {
    if fit == VideoFit::Fill
        || rect_w <= 0.0
        || rect_h <= 0.0
        || video_w == 0
        || video_h == 0
    {
        return VideoUvRect::default();
    }

    let rect_aspect = rect_w / rect_h;
    let video_aspect = (video_w as f32) / (video_h as f32);
    if (rect_aspect - video_aspect).abs() <= 1e-4 {
        return VideoUvRect::default();
    }

    match fit {
        VideoFit::Fill => VideoUvRect::default(),
        VideoFit::Cover => {
            if video_aspect > rect_aspect {
                // Video is wider than target: crop left/right equally.
                let visible_u = rect_aspect / video_aspect;
                let margin = (1.0 - visible_u) * 0.5;
                VideoUvRect {
                    u0: margin,
                    v0: 0.0,
                    u1: 1.0 - margin,
                    v1: 1.0,
                }
            } else {
                // Video is taller than target: crop top/bottom equally.
                let visible_v = video_aspect / rect_aspect;
                let margin = (1.0 - visible_v) * 0.5;
                VideoUvRect {
                    u0: 0.0,
                    v0: margin,
                    u1: 1.0,
                    v1: 1.0 - margin,
                }
            }
        }
        VideoFit::Contain => {
            if video_aspect > rect_aspect {
                // Video is wider than target: letterbox top/bottom.
                let scale_v = video_aspect / rect_aspect;
                let pad = (scale_v - 1.0) * 0.5;
                VideoUvRect {
                    u0: 0.0,
                    v0: -pad,
                    u1: 1.0,
                    v1: 1.0 + pad,
                }
            } else {
                // Video is taller than target: pillarbox left/right.
                let scale_u = rect_aspect / video_aspect;
                let pad = (scale_u - 1.0) * 0.5;
                VideoUvRect {
                    u0: -pad,
                    v0: 0.0,
                    u1: 1.0 + pad,
                    v1: 1.0,
                }
            }
        }
    }
}

/// Parameters for emitting a single rounded video quad into a vertex buffer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoQuadParams {
    pub rect: Rect,
    pub surface_w: f32,
    pub surface_h: f32,
    pub video_w: u32,
    pub video_h: u32,
    pub radius: f32,
    pub fit: VideoFit,
    pub opacity: f32,
    pub color_space: VideoColorSpace,
    pub color_range: VideoColorRange,
}

/// Interleaved vertex layout matching `shaders/video_yuv.wgsl` (48 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, PartialEq)]
pub struct VideoVertex {
    pub pos: [f32; 2],
    pub local_uv: [f32; 2],
    pub video_uv: [f32; 2],
    pub rect_half_size: [f32; 2],
    /// `(radius, opacity, color_space_code, color_range_code)`
    pub params: [f32; 4],
}

impl VideoVertex {
    /// Vertex buffer descriptor matching `shaders/video_yuv.wgsl`.
    #[must_use]
    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 8,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 24,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_vertex_layout_size_is_48_bytes() {
        assert_eq!(std::mem::size_of::<VideoVertex>(), 48);
        assert_eq!(VideoVertex::desc().array_stride, 48);
        assert_eq!(VideoVertex::desc().attributes.len(), 5);
    }

    #[test]
    fn uv_fit_fill_always_spans_unit_square() {
        let uv = compute_video_uv_fit(400.0, 400.0, 1920, 1080, VideoFit::Fill);
        assert_eq!(uv, VideoUvRect::default());
    }

    #[test]
    fn uv_fit_cover_crops_excess_axis_symmetrically() {
        // 16:9 video in 1:1 square -> crop horizontally, visible U = 9/16 = 0.5625.
        let uv = compute_video_uv_fit(200.0, 200.0, 1600, 900, VideoFit::Cover);
        assert!((uv.u0 - 0.21875).abs() < 1e-5, "got {uv:?}");
        assert!((uv.u1 - 0.78125).abs() < 1e-5, "got {uv:?}");
        assert_eq!((uv.v0, uv.v1), (0.0, 1.0));

        // 1:2 portrait video in 1:1 square -> crop vertically, visible V = 0.5.
        let uv_tall = compute_video_uv_fit(200.0, 200.0, 500, 1000, VideoFit::Cover);
        assert_eq!((uv_tall.u0, uv_tall.u1), (0.0, 1.0));
        assert!((uv_tall.v0 - 0.25).abs() < 1e-5);
        assert!((uv_tall.v1 - 0.75).abs() < 1e-5);
    }

    #[test]
    fn uv_fit_contain_letterboxes_and_pillarboxes_symmetrically() {
        // 2:1 video in 1:1 square -> letterbox top/bottom, scale_v = 2.0, v in [-0.5, 1.5].
        let uv = compute_video_uv_fit(200.0, 200.0, 2000, 1000, VideoFit::Contain);
        assert_eq!((uv.u0, uv.u1), (0.0, 1.0));
        assert!((uv.v0 + 0.5).abs() < 1e-5, "got {uv:?}");
        assert!((uv.v1 - 1.5).abs() < 1e-5, "got {uv:?}");

        // 1:2 video in 1:1 square -> pillarbox left/right, scale_u = 2.0, u in [-0.5, 1.5].
        let uv_tall = compute_video_uv_fit(200.0, 200.0, 500, 1000, VideoFit::Contain);
        assert!((uv_tall.u0 + 0.5).abs() < 1e-5, "got {uv_tall:?}");
        assert!((uv_tall.u1 - 1.5).abs() < 1e-5, "got {uv_tall:?}");
        assert_eq!((uv_tall.v0, uv_tall.v1), (0.0, 1.0));
    }

    #[test]
    fn uv_fit_handles_zero_dimensions_gracefully() {
        assert_eq!(
            compute_video_uv_fit(0.0, 100.0, 1920, 1080, VideoFit::Contain),
            VideoUvRect::default()
        );
        assert_eq!(
            compute_video_uv_fit(100.0, 100.0, 0, 1080, VideoFit::Cover),
            VideoUvRect::default()
        );
    }
}
