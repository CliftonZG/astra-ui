//! Software video frame cache bridging [`astra_render::take_pending_video_frames`] to [`RgbaCanvas`].

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use astra_render::{PendingVideoFrame, Rect, VideoFit as RenderVideoFit, VideoPlanes};

use crate::raster::RgbaCanvas;
use crate::video::{
    blit_rgba_to_canvas, compute_fit_rects, i420_to_rgba8, nv12_to_rgba8, rgb565_to_rgba8, VideoFit,
};

#[derive(Debug, Clone)]
struct CachedRgbaFrame {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

static SOFTWARE_VIDEO_CACHE: OnceLock<Mutex<HashMap<u64, CachedRgbaFrame>>> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<u64, CachedRgbaFrame>> {
    SOFTWARE_VIDEO_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn map_fit(fit: RenderVideoFit) -> VideoFit {
    match fit {
        RenderVideoFit::Contain => VideoFit::Contain,
        RenderVideoFit::Cover => VideoFit::Cover,
        RenderVideoFit::Fill => VideoFit::Fill,
    }
}

fn decode_to_rgba(frame: PendingVideoFrame) -> Option<CachedRgbaFrame> {
    let (w, h) = (frame.width, frame.height);
    if w == 0 || h == 0 {
        return None;
    }
    let pixel_bytes = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    let mut rgba = vec![0u8; pixel_bytes];

    match frame.planes {
        VideoPlanes::Rgba8 { data, stride } => {
            let row_bytes = (w as usize) * 4;
            let stride = stride as usize;
            if stride < row_bytes || data.len() < stride.saturating_mul(h as usize) {
                return None;
            }
            for row in 0..(h as usize) {
                let src = &data[row * stride..row * stride + row_bytes];
                let dst = &mut rgba[row * row_bytes..(row + 1) * row_bytes];
                dst.copy_from_slice(src);
            }
        }
        VideoPlanes::Nv12 {
            y,
            y_stride,
            uv,
            uv_stride,
        } => {
            nv12_to_rgba8(&y, &uv, w, h, y_stride as usize, uv_stride as usize, &mut rgba).ok()?;
        }
        VideoPlanes::I420 {
            y,
            y_stride,
            u,
            u_stride,
            v,
            v_stride,
        } => {
            i420_to_rgba8(
                &y,
                &u,
                &v,
                w,
                h,
                y_stride as usize,
                u_stride as usize,
                v_stride as usize,
                &mut rgba,
            )
            .ok()?;
        }
        VideoPlanes::Rgb565 { data, stride } => {
            let row_bytes = (w as usize) * 2;
            let stride = stride as usize;
            if stride == row_bytes {
                rgb565_to_rgba8(&data, w, h, &mut rgba).ok()?;
            } else {
                if stride < row_bytes || data.len() < stride.saturating_mul(h as usize) {
                    return None;
                }
                let mut packed = Vec::with_capacity(row_bytes * (h as usize));
                for row in 0..(h as usize) {
                    packed.extend_from_slice(&data[row * stride..row * stride + row_bytes]);
                }
                rgb565_to_rgba8(&packed, w, h, &mut rgba).ok()?;
            }
        }
        VideoPlanes::ExternalHandle { .. } => return None,
    }

    Some(CachedRgbaFrame {
        width: w,
        height: h,
        rgba,
    })
}

/// Drains pending frames from [`astra_render::take_pending_video_frames`] into the CPU cache.
///
/// Returns the number of frames decoded and cached.
pub fn sync_pending_video_frames() -> usize {
    let pending = astra_render::take_pending_video_frames();
    if pending.is_empty() {
        return 0;
    }
    let Ok(mut map) = cache().lock() else {
        return 0;
    };
    let mut cached = 0;
    for frame in pending {
        let surface_id = frame.surface_id;
        if let Some(decoded) = decode_to_rgba(frame) {
            map.insert(surface_id, decoded);
            cached += 1;
        }
    }
    cached
}

/// Removes a cached software video surface by `surface_id`.
pub fn remove_cached_video_surface(surface_id: u64) -> bool {
    cache()
        .lock()
        .ok()
        .is_some_and(|mut map| map.remove(&surface_id).is_some())
}

fn rrect_coverage(px: f32, py: f32, r: Rect, radius: f32) -> f32 {
    if radius <= 0.0 {
        return 1.0;
    }
    let (hw, hh) = (r.width * 0.5, r.height * 0.5);
    let rad = radius.min(hw.min(hh)).max(0.0);
    let qx = (px - (r.x + hw)).abs() - hw + rad;
    let qy = (py - (r.y + hh)).abs() - hh + rad;
    let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
    (0.5 - dist).clamp(0.0, 1.0)
}

/// Drains pending video frames and composites `surface_id` into `canvas`.
///
/// Returns `true` if a cached frame was found and rendered.
pub fn render_video_surface(
    canvas: &mut RgbaCanvas,
    surface_id: u64,
    dst: Rect,
    radius: f32,
    fit: RenderVideoFit,
    opacity: f32,
) -> bool {
    let _ = sync_pending_video_frames();
    let frame = {
        let Ok(map) = cache().lock() else {
            return false;
        };
        map.get(&surface_id).cloned()
    };
    let Some(frame) = frame else {
        return false;
    };

    let alpha = opacity.clamp(0.0, 1.0);
    if alpha <= 0.0 || dst.width <= 0.0 || dst.height <= 0.0 {
        return true;
    }

    let sw_fit = map_fit(fit);
    if radius <= 0.0 && alpha >= 0.999 && canvas.is_unclipped_full_opacity() {
        return blit_rgba_to_canvas(canvas, &frame.rgba, frame.width, frame.height, dst, sw_fit)
            .is_ok();
    }

    let (src_crop, target) = compute_fit_rects(frame.width, frame.height, dst, sw_fit);
    if target.width <= 0.0 || target.height <= 0.0 {
        return true;
    }
    let (x0, y0, x1, y1) = canvas.clipped_bounds(target);
    for py in y0..y1 {
        let cy = py as f32 + 0.5;
        let v = ((cy - target.y) / target.height).clamp(0.0, 0.999_999);
        let sy = ((src_crop.y + v * src_crop.height) as u32).min(frame.height - 1);
        for px in x0..x1 {
            let cx = px as f32 + 0.5;
            let cov = rrect_coverage(cx, cy, dst, radius);
            if cov <= 0.0 {
                continue;
            }
            let u = ((cx - target.x) / target.width).clamp(0.0, 0.999_999);
            let sx = ((src_crop.x + u * src_crop.width) as u32).min(frame.width - 1);
            let idx = ((sy * frame.width + sx) * 4) as usize;
            let rgb = [
                f32::from(frame.rgba[idx]) / 255.0,
                f32::from(frame.rgba[idx + 1]) / 255.0,
                f32::from(frame.rgba[idx + 2]) / 255.0,
            ];
            let px_a = (f32::from(frame.rgba[idx + 3]) / 255.0) * alpha * cov;
            canvas.blend(px, py, rgb, px_a);
        }
    }
    true
}
