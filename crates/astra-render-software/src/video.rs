//! CPU video color-space conversion, aspect-fit software blitting, and embedded Linux
//! DRM/KMS hardware overlay plane abstractions.

mod cache;
mod drm;

use std::fmt;

use astra_render::Rect;

use crate::raster::RgbaCanvas;

pub use cache::{remove_cached_video_surface, render_video_surface, sync_pending_video_frames};
pub use drm::{
    place_video_overlay, punch_overlay_hole, DrmOverlayError, DrmOverlayPlane,
    MockDrmOverlayPlane, OverlayFormat, OverlayPlaneConfig, OverlayPlaneRect,
};

/// Errors returned by CPU video color conversion and blitting routines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoConvertError {
    /// Video frame dimensions are zero or invalid for the requested subsampling.
    InvalidDimensions { width: u32, height: u32 },
    /// A source plane or stride is smaller than required for the frame dimensions.
    PlaneTooSmall { required: usize, available: usize },
    /// Destination RGBA buffer is smaller than `width * height * 4`.
    DestinationTooSmall { required: usize, available: usize },
}

impl fmt::Display for VideoConvertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::InvalidDimensions { width, height } => {
                write!(f, "invalid video dimensions: {width}x{height}")
            }
            Self::PlaneTooSmall {
                required,
                available,
            } => write!(
                f,
                "source video plane too small: need {required} bytes, have {available}"
            ),
            Self::DestinationTooSmall {
                required,
                available,
            } => write!(
                f,
                "destination RGBA buffer too small: need {required} bytes, have {available}"
            ),
        }
    }
}

impl std::error::Error for VideoConvertError {}

/// Aspect-ratio fitting mode when blitting or placing video inside a target rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoFit {
    /// Preserves aspect ratio inside `dst`, letterboxing/pillarboxing any spare area.
    Contain,
    /// Preserves aspect ratio while filling `dst` completely, center-cropping overflow.
    Cover,
    /// Stretches the source frame to fill `dst` without preserving aspect ratio.
    Fill,
}

#[inline]
fn yuv_to_rgba_bt601(y: u8, u: u8, v: u8) -> [u8; 4] {
    let c = i32::from(y) - 16;
    let d = i32::from(u) - 128;
    let e = i32::from(v) - 128;
    let r = ((298 * c + 409 * e + 128) >> 8).clamp(0, 255) as u8;
    let g = ((298 * c - 100 * d - 208 * e + 128) >> 8).clamp(0, 255) as u8;
    let b = ((298 * c + 516 * d + 128) >> 8).clamp(0, 255) as u8;
    [r, g, b, 255]
}

#[inline]
fn rgb565_be_to_rgba(hi: u8, lo: u8) -> [u8; 4] {
    let v = u16::from_be_bytes([hi, lo]);
    let r5 = ((v >> 11) & 0x1F) as u8;
    let g6 = ((v >> 5) & 0x3F) as u8;
    let b5 = (v & 0x1F) as u8;
    [
        (r5 << 3) | (r5 >> 2),
        (g6 << 2) | (g6 >> 4),
        (b5 << 3) | (b5 >> 2),
        255,
    ]
}

fn validate_dims_and_dst(
    width: u32,
    height: u32,
    dst_len: usize,
) -> Result<usize, VideoConvertError> {
    if width == 0 || height == 0 {
        return Err(VideoConvertError::InvalidDimensions { width, height });
    }
    let required = (width as usize) * (height as usize) * 4;
    if dst_len < required {
        return Err(VideoConvertError::DestinationTooSmall {
            required,
            available: dst_len,
        });
    }
    Ok(required)
}

fn validate_plane(
    plane: &[u8],
    stride: usize,
    row_bytes: usize,
    rows: usize,
) -> Result<(), VideoConvertError> {
    let required = if rows == 0 {
        0
    } else {
        (rows - 1) * stride + row_bytes
    };
    if stride < row_bytes || plane.len() < required {
        return Err(VideoConvertError::PlaneTooSmall {
            required: required.max(row_bytes),
            available: plane.len(),
        });
    }
    Ok(())
}

/// Converts a semi-planar NV12 (4:2:0 Y + interleaved UV) frame to RGBA8 using BT.601 math.
pub fn nv12_to_rgba8(
    y_plane: &[u8],
    uv_plane: &[u8],
    width: u32,
    height: u32,
    y_stride: usize,
    uv_stride: usize,
    dst_rgba: &mut [u8],
) -> Result<(), VideoConvertError> {
    validate_dims_and_dst(width, height, dst_rgba.len())?;
    let (w, h) = (width as usize, height as usize);
    let chroma_h = h.div_ceil(2);
    let uv_row_bytes = w.div_ceil(2) * 2;
    validate_plane(y_plane, y_stride, w, h)?;
    validate_plane(uv_plane, uv_stride, uv_row_bytes, chroma_h)?;

    for y in 0..h {
        let y_row = &y_plane[y * y_stride..y * y_stride + w];
        let uv_row = &uv_plane[(y / 2) * uv_stride..(y / 2) * uv_stride + uv_row_bytes];
        let dst_row = &mut dst_rgba[y * w * 4..(y + 1) * w * 4];
        for (x, &luma) in y_row.iter().enumerate() {
            let uv_idx = (x / 2) * 2;
            let px = yuv_to_rgba_bt601(luma, uv_row[uv_idx], uv_row[uv_idx + 1]);
            dst_row[x * 4..x * 4 + 4].copy_from_slice(&px);
        }
    }
    Ok(())
}

/// Converts a planar I420 / YUV420p (Y, U, V) frame to RGBA8 using BT.601 math.
#[allow(clippy::too_many_arguments)]
pub fn i420_to_rgba8(
    y_plane: &[u8],
    u_plane: &[u8],
    v_plane: &[u8],
    width: u32,
    height: u32,
    y_stride: usize,
    u_stride: usize,
    v_stride: usize,
    dst_rgba: &mut [u8],
) -> Result<(), VideoConvertError> {
    validate_dims_and_dst(width, height, dst_rgba.len())?;
    let (w, h) = (width as usize, height as usize);
    let chroma_w = w.div_ceil(2);
    let chroma_h = h.div_ceil(2);
    validate_plane(y_plane, y_stride, w, h)?;
    validate_plane(u_plane, u_stride, chroma_w, chroma_h)?;
    validate_plane(v_plane, v_stride, chroma_w, chroma_h)?;

    for y in 0..h {
        let y_row = &y_plane[y * y_stride..y * y_stride + w];
        let u_row = &u_plane[(y / 2) * u_stride..(y / 2) * u_stride + chroma_w];
        let v_row = &v_plane[(y / 2) * v_stride..(y / 2) * v_stride + chroma_w];
        let dst_row = &mut dst_rgba[y * w * 4..(y + 1) * w * 4];
        for (x, &luma) in y_row.iter().enumerate() {
            let cx = x / 2;
            let px = yuv_to_rgba_bt601(luma, u_row[cx], v_row[cx]);
            dst_row[x * 4..x * 4 + 4].copy_from_slice(&px);
        }
    }
    Ok(())
}

/// Converts a big-endian RGB565 frame into packed RGBA8 pixels.
pub fn rgb565_to_rgba8(
    src_rgb565: &[u8],
    width: u32,
    height: u32,
    dst_rgba: &mut [u8],
) -> Result<(), VideoConvertError> {
    validate_dims_and_dst(width, height, dst_rgba.len())?;
    let required = (width as usize) * (height as usize) * 2;
    if src_rgb565.len() < required {
        return Err(VideoConvertError::PlaneTooSmall {
            required,
            available: src_rgb565.len(),
        });
    }
    for (src, dst) in src_rgb565[..required]
        .as_chunks::<2>()
        .0
        .iter()
        .zip(dst_rgba.as_chunks_mut::<4>().0.iter_mut())
    {
        dst.copy_from_slice(&rgb565_be_to_rgba(src[0], src[1]));
    }
    Ok(())
}

/// Computes `(src_crop, dst_rect)` for aspect-fitting a `src_w x src_h` video into `dst`.
#[must_use]
pub fn compute_fit_rects(src_w: u32, src_h: u32, dst: Rect, fit: VideoFit) -> (Rect, Rect) {
    let full_src = Rect::new(0.0, 0.0, src_w as f32, src_h as f32);
    if src_w == 0 || src_h == 0 || dst.width <= 0.0 || dst.height <= 0.0 {
        return (full_src, dst);
    }
    let src_aspect = src_w as f32 / src_h as f32;
    let dst_aspect = dst.width / dst.height;

    match fit {
        VideoFit::Fill => (full_src, dst),
        VideoFit::Contain => {
            let (w, h) = if src_aspect > dst_aspect {
                (dst.width, dst.width / src_aspect)
            } else {
                (dst.height * src_aspect, dst.height)
            };
            let x = dst.x + (dst.width - w) * 0.5;
            let y = dst.y + (dst.height - h) * 0.5;
            (full_src, Rect::new(x, y, w, h))
        }
        VideoFit::Cover => {
            let (cw, ch) = if src_aspect > dst_aspect {
                (src_h as f32 * dst_aspect, src_h as f32)
            } else {
                (src_w as f32, src_w as f32 / dst_aspect)
            };
            let cx = (src_w as f32 - cw) * 0.5;
            let cy = (src_h as f32 - ch) * 0.5;
            (Rect::new(cx, cy, cw, ch), dst)
        }
    }
}

fn blit_sampled<F: Fn(u32, u32) -> [u8; 4]>(
    canvas: &mut RgbaCanvas,
    src_w: u32,
    src_h: u32,
    dst: Rect,
    fit: VideoFit,
    sample: F,
) {
    let (src_crop, target) = compute_fit_rects(src_w, src_h, dst, fit);
    if target.width <= 0.0 || target.height <= 0.0 {
        return;
    }
    let x0 = (target.x.floor() as i32).max(0) as u32;
    let y0 = (target.y.floor() as i32).max(0) as u32;
    let x1 = (target.x + target.width).ceil().max(0.0).min(canvas.width as f32) as u32;
    let y1 = (target.y + target.height).ceil().max(0.0).min(canvas.height as f32) as u32;

    for py in y0..y1 {
        let v = ((py as f32 + 0.5 - target.y) / target.height).clamp(0.0, 0.999_999);
        let sy = ((src_crop.y + v * src_crop.height) as u32).min(src_h - 1);
        for px in x0..x1 {
            let u = ((px as f32 + 0.5 - target.x) / target.width).clamp(0.0, 0.999_999);
            let sx = ((src_crop.x + u * src_crop.width) as u32).min(src_w - 1);
            let rgba = sample(sx, sy);
            let idx = ((py * canvas.width + px) * 4) as usize;
            canvas.pixels[idx..idx + 4].copy_from_slice(&rgba);
        }
    }
}

/// Blits an RGBA8 video frame into `canvas` using the requested [`VideoFit`] mode.
pub fn blit_rgba_to_canvas(
    canvas: &mut RgbaCanvas,
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
    dst: Rect,
    fit: VideoFit,
) -> Result<(), VideoConvertError> {
    if src_w == 0 || src_h == 0 {
        return Err(VideoConvertError::InvalidDimensions {
            width: src_w,
            height: src_h,
        });
    }
    let required = (src_w as usize) * (src_h as usize) * 4;
    if src_rgba.len() < required {
        return Err(VideoConvertError::PlaneTooSmall {
            required,
            available: src_rgba.len(),
        });
    }
    blit_sampled(canvas, src_w, src_h, dst, fit, |sx, sy| {
        let i = ((sy * src_w + sx) * 4) as usize;
        [
            src_rgba[i],
            src_rgba[i + 1],
            src_rgba[i + 2],
            src_rgba[i + 3],
        ]
    });
    Ok(())
}

/// Blits a big-endian RGB565 video frame directly into `canvas` without an intermediate buffer.
pub fn blit_rgb565_to_canvas(
    canvas: &mut RgbaCanvas,
    src_rgb565: &[u8],
    src_w: u32,
    src_h: u32,
    dst: Rect,
    fit: VideoFit,
) -> Result<(), VideoConvertError> {
    if src_w == 0 || src_h == 0 {
        return Err(VideoConvertError::InvalidDimensions {
            width: src_w,
            height: src_h,
        });
    }
    let required = (src_w as usize) * (src_h as usize) * 2;
    if src_rgb565.len() < required {
        return Err(VideoConvertError::PlaneTooSmall {
            required,
            available: src_rgb565.len(),
        });
    }
    blit_sampled(canvas, src_w, src_h, dst, fit, |sx, sy| {
        let i = ((sy * src_w + sx) * 2) as usize;
        rgb565_be_to_rgba(src_rgb565[i], src_rgb565[i + 1])
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_embedded::encode_rgb565_be;

    #[test]
    fn nv12_and_i420_bt601_conversion_accuracy() {
        let y = [81u8; 4];
        let uv = [90u8, 240u8];
        let u = [90u8];
        let v = [240u8];
        let mut nv12_out = [0u8; 16];
        let mut i420_out = [0u8; 16];

        nv12_to_rgba8(&y, &uv, 2, 2, 2, 2, &mut nv12_out).unwrap();
        i420_to_rgba8(&y, &u, &v, 2, 2, 2, 1, 1, &mut i420_out).unwrap();
        assert_eq!(nv12_out, i420_out);
        for px in nv12_out.as_chunks::<4>().0 {
            assert!(px[0] >= 252, "red channel too low: {}", px[0]);
            assert!(px[1] <= 3, "green channel too high: {}", px[1]);
            assert!(px[2] <= 3, "blue channel too high: {}", px[2]);
            assert_eq!(px[3], 255);
        }
    }

    #[test]
    fn rgb565_blit_contain_letterboxes_inside_canvas() {
        let mut canvas = RgbaCanvas::new(16, 16, [10, 20, 30, 255]);
        let mut rgb565 = [0u8; 4 * 2 * 2];
        let green = encode_rgb565_be(0, 255, 0);
        for px in rgb565.as_chunks_mut::<2>().0 {
            px.copy_from_slice(&green);
        }

        blit_rgb565_to_canvas(
            &mut canvas,
            &rgb565,
            4,
            2,
            Rect::new(0.0, 0.0, 16.0, 16.0),
            VideoFit::Contain,
        )
        .unwrap();

        assert_eq!(canvas.pixel(8, 1), [10, 20, 30, 255]);
        assert_eq!(canvas.pixel(8, 8), [0, 255, 0, 255]);
        assert_eq!(canvas.pixel(8, 14), [10, 20, 30, 255]);
    }
}
