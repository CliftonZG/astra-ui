//! Low-level SDF, ripple, and glyph-atlas vertex emission helpers for the `wgpu` tessellator.

use crate::tessellator::Vertex;
use astra_render::{ColorRgba, Rect, TextWeightStyle};
use astra_text::{FontStyle, ShapedLine};

/// Converts a single sRGB color channel in `[0.0, 1.0]` to linear light space.
///
/// Swapchains using an `*Srgb` format automatically encode linear shader outputs back
/// to sRGB, so converting input sRGB colors to linear prevents double-gamma washout.
#[inline]
#[must_use]
pub fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) fn scale_alpha(c: ColorRgba, opacity: f32) -> [f32; 4] {
    [
        srgb_to_linear(c.r),
        srgb_to_linear(c.g),
        srgb_to_linear(c.b),
        c.a * opacity,
    ]
}

pub(crate) fn map_text_style(style: TextWeightStyle) -> FontStyle {
    match style {
        TextWeightStyle::Sans => FontStyle::Sans,
        TextWeightStyle::SansMedium => FontStyle::SansMedium,
        TextWeightStyle::SansBold => FontStyle::SansBold,
        TextWeightStyle::Mono => FontStyle::Mono,
        TextWeightStyle::MonoBold => FontStyle::MonoBold,
        TextWeightStyle::MonoItalic => FontStyle::MonoItalic,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn push_shaped_line(
    out: &mut Vec<Vertex>,
    shaped: &ShapedLine,
    origin_x: f32,
    origin_y: f32,
    dpi: f32,
    color: [f32; 4],
    w: f32,
    h: f32,
) {
    for g in &shaped.glyphs {
        let gw = g.region.width as f32 / dpi;
        let gh = g.region.height as f32 / dpi;
        let r = Rect::new(origin_x + g.x, origin_y + g.y, gw, gh);
        push_glyph_quad(
            out,
            r,
            color,
            [g.region.u0, g.region.v0, g.region.u1, g.region.v1],
            w,
            h,
        );
    }
}

fn to_ndc(x: f32, y: f32, w: f32, h: f32) -> [f32; 2] {
    [(x / w) * 2.0 - 1.0, 1.0 - (y / h) * 2.0]
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn push_ripple_quad(
    out: &mut Vec<Vertex>,
    rect: Rect,
    radius: f32,
    center: (f32, f32),
    ripple_radius: f32,
    color: [f32; 4],
    w: f32,
    h: f32,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 || ripple_radius <= 0.0 {
        return;
    }
    let u = ((center.0 - rect.x) / rect.width).clamp(0.0, 1.0);
    let v = ((center.1 - rect.y) / rect.height).clamp(0.0, 1.0);
    let packed = (u * 1024.0).round() * 2048.0 + (v * 1024.0).round();
    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.x + rect.width;
    let y1 = rect.y + rect.height;
    let half = [rect.width * 0.5, rect.height * 0.5];
    let params = [radius, ripple_radius, 4.0, packed];
    let v0 = Vertex { pos: to_ndc(x0, y0, w, h), color, uv: [0.0, 0.0], rect_half_size: half, params };
    let v1 = Vertex { pos: to_ndc(x1, y0, w, h), color, uv: [1.0, 0.0], rect_half_size: half, params };
    let v2 = Vertex { pos: to_ndc(x1, y1, w, h), color, uv: [1.0, 1.0], rect_half_size: half, params };
    let v3 = Vertex { pos: to_ndc(x0, y1, w, h), color, uv: [0.0, 1.0], rect_half_size: half, params };
    out.extend_from_slice(&[v0, v1, v2, v0, v2, v3]);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn push_sdf_quad(
    out: &mut Vec<Vertex>,
    rect: Rect,
    color: [f32; 4],
    radius: f32,
    param1: f32,
    mode: f32,
    w: f32,
    h: f32,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let tl = to_ndc(rect.x, rect.y, w, h);
    let tr = to_ndc(rect.x + rect.width, rect.y, w, h);
    let br = to_ndc(rect.x + rect.width, rect.y + rect.height, w, h);
    let bl = to_ndc(rect.x, rect.y + rect.height, w, h);
    let half = [rect.width * 0.5, rect.height * 0.5];
    let params = [radius, param1, mode, 0.0];
    out.extend_from_slice(&[
        Vertex { pos: tl, color, uv: [0.0, 0.0], rect_half_size: half, params },
        Vertex { pos: bl, color, uv: [0.0, 1.0], rect_half_size: half, params },
        Vertex { pos: tr, color, uv: [1.0, 0.0], rect_half_size: half, params },
        Vertex { pos: tr, color, uv: [1.0, 0.0], rect_half_size: half, params },
        Vertex { pos: bl, color, uv: [0.0, 1.0], rect_half_size: half, params },
        Vertex { pos: br, color, uv: [1.0, 1.0], rect_half_size: half, params },
    ]);
}

pub(crate) fn push_glyph_quad(
    out: &mut Vec<Vertex>,
    rect: Rect,
    color: [f32; 4],
    uvs: [f32; 4],
    w: f32,
    h: f32,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let tl = to_ndc(rect.x, rect.y, w, h);
    let tr = to_ndc(rect.x + rect.width, rect.y, w, h);
    let br = to_ndc(rect.x + rect.width, rect.y + rect.height, w, h);
    let bl = to_ndc(rect.x, rect.y + rect.height, w, h);
    let half = [rect.width * 0.5, rect.height * 0.5];
    let params = [0.0, 0.0, 3.0, 0.0];
    out.extend_from_slice(&[
        Vertex { pos: tl, color, uv: [uvs[0], uvs[1]], rect_half_size: half, params },
        Vertex { pos: bl, color, uv: [uvs[0], uvs[3]], rect_half_size: half, params },
        Vertex { pos: tr, color, uv: [uvs[2], uvs[1]], rect_half_size: half, params },
        Vertex { pos: tr, color, uv: [uvs[2], uvs[1]], rect_half_size: half, params },
        Vertex { pos: bl, color, uv: [uvs[0], uvs[3]], rect_half_size: half, params },
        Vertex { pos: br, color, uv: [uvs[2], uvs[3]], rect_half_size: half, params },
    ]);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn push_hairline_quad(
    out: &mut Vec<Vertex>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    color: [f32; 4],
    dpi: f32,
    w: f32,
    h: f32,
) {
    let px = 1.0 / dpi;
    let snap = |v: f32| (v * dpi).round() / dpi;
    let rect = if (x1 - x0).abs() >= (y1 - y0).abs() {
        let sx0 = snap(x0.min(x1));
        let sx1 = snap(x0.max(x1));
        let sy = snap((y0 + y1) * 0.5);
        Rect::new(sx0, sy, (sx1 - sx0).max(0.0), px)
    } else {
        let sx = snap((x0 + x1) * 0.5);
        let sy0 = snap(y0.min(y1));
        let sy1 = snap(y0.max(y1));
        Rect::new(sx, sy0, px, (sy1 - sy0).max(0.0))
    };
    push_sdf_quad(out, rect, color, 0.0, 0.0, 0.0, w, h);
}
