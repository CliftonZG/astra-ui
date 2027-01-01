//! Low-level SDF, ripple, hairline, and glyph-atlas vertex emission helpers for the `wgpu` tessellator.

use crate::tessellator::Vertex;
use astra_render::{
    resolve_rich_segments, ColorRgba, Rect, RichSpan, TextDecoration, TextWeightStyle,
};
use astra_text::{FontStyle, ShapedLine, TextEngine};

/// Logical surface dimensions and DPI scale passed to tessellation helpers.
#[derive(Clone, Copy)]
pub(crate) struct SurfaceMetrics {
    pub w: f32,
    pub h: f32,
    pub dpi: f32,
}

/// SDF fragment parameters packed into vertex attributes.
#[derive(Clone, Copy)]
pub(crate) struct SdfParams {
    pub radius: f32,
    pub param1: f32,
    pub mode: f32,
}

/// Geometry descriptor for a radial ink ripple clipped to a rounded rectangle.
#[derive(Clone, Copy)]
pub(crate) struct RippleSpec {
    pub rect: Rect,
    pub radius: f32,
    pub center: (f32, f32),
    pub ripple_radius: f32,
}

/// Endpoints of an axis-aligned 1-physical-pixel hairline divider.
#[derive(Clone, Copy)]
pub(crate) struct HairlineSpec {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// Geometry and endpoint colors for a rounded linear gradient quad.
#[derive(Clone, Copy)]
pub(crate) struct GradientSpec {
    pub rect: Rect,
    pub radius: f32,
    pub angle_deg: f32,
    pub start_color: [f32; 4],
    pub end_color: [f32; 4],
}

pub(crate) fn push_gradient_quad(
    out: &mut Vec<Vertex>,
    spec: GradientSpec,
    surface: SurfaceMetrics,
) {
    let rect = spec.rect;
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let rad = spec.angle_deg.to_radians();
    let (dx, dy) = (rad.cos(), rad.sin());
    let proj = |u: f32, v: f32| {
        let p = (u - 0.5) * dx + (v - 0.5) * dy;
        let span = dx.abs() * 0.5 + dy.abs() * 0.5;
        if span > 1e-5 {
            (p / (span * 2.0) + 0.5).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let lerp_color = |t: f32| -> [f32; 4] {
        [
            spec.start_color[0] + (spec.end_color[0] - spec.start_color[0]) * t,
            spec.start_color[1] + (spec.end_color[1] - spec.start_color[1]) * t,
            spec.start_color[2] + (spec.end_color[2] - spec.start_color[2]) * t,
            spec.start_color[3] + (spec.end_color[3] - spec.start_color[3]) * t,
        ]
    };
    let c_tl = lerp_color(proj(0.0, 0.0));
    let c_tr = lerp_color(proj(1.0, 0.0));
    let c_br = lerp_color(proj(1.0, 1.0));
    let c_bl = lerp_color(proj(0.0, 1.0));
    let tl = to_ndc(rect.x, rect.y, surface);
    let tr = to_ndc(rect.x + rect.width, rect.y, surface);
    let br = to_ndc(rect.x + rect.width, rect.y + rect.height, surface);
    let bl = to_ndc(rect.x, rect.y + rect.height, surface);
    let half = [rect.width * 0.5, rect.height * 0.5];
    let params = [spec.radius, 0.0, 0.0, 0.0];
    out.extend_from_slice(&[
        Vertex {
            pos: tl,
            color: c_tl,
            uv: [0.0, 0.0],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: bl,
            color: c_bl,
            uv: [0.0, 1.0],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: tr,
            color: c_tr,
            uv: [1.0, 0.0],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: tr,
            color: c_tr,
            uv: [1.0, 0.0],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: bl,
            color: c_bl,
            uv: [0.0, 1.0],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: br,
            color: c_br,
            uv: [1.0, 1.0],
            rect_half_size: half,
            params,
        },
    ]);
}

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
        TextWeightStyle::SansSemiBold => FontStyle::SansSemiBold,
        TextWeightStyle::SansBold => FontStyle::SansBold,
        TextWeightStyle::Mono => FontStyle::Mono,
        TextWeightStyle::MonoBold => FontStyle::MonoBold,
        TextWeightStyle::MonoItalic => FontStyle::MonoItalic,
        TextWeightStyle::Display => FontStyle::Display,
    }
}

pub(crate) fn push_glyphs(
    out: &mut Vec<Vertex>,
    glyphs: &[astra_text::PositionedGlyph],
    origin: (f32, f32),
    color: [f32; 4],
    surface: SurfaceMetrics,
) {
    for g in glyphs {
        let gw = g.region.width as f32 * g.scale / surface.dpi;
        let gh = g.region.height as f32 * g.scale / surface.dpi;
        let r = Rect::new(origin.0 + g.x, origin.1 + g.y, gw, gh);
        push_glyph_quad(
            out,
            r,
            color,
            [g.region.u0, g.region.v0, g.region.u1, g.region.v1],
            surface,
        );
    }
}

pub(crate) fn push_gradient_shaped_line(
    out: &mut Vec<Vertex>,
    shaped: &ShapedLine,
    origin: (f32, f32),
    start_color: [f32; 4],
    end_color: [f32; 4],
    surface: SurfaceMetrics,
) {
    let total_w = shaped.width.max(1.0);
    let lerp = |a: [f32; 4], b: [f32; 4], t: f32| -> [f32; 4] {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ]
    };
    let params = [0.0, 0.0, 3.0, 0.0];
    for g in &shaped.glyphs {
        let gw = g.region.width as f32 * g.scale / surface.dpi;
        let gh = g.region.height as f32 * g.scale / surface.dpi;
        if gw <= 0.0 || gh <= 0.0 {
            continue;
        }
        let x0 = origin.0 + g.x;
        let y0 = origin.1 + g.y;
        let t0 = (g.x / total_w).clamp(0.0, 1.0);
        let t1 = ((g.x + gw) / total_w).clamp(0.0, 1.0);
        let c0 = lerp(start_color, end_color, t0);
        let c1 = lerp(start_color, end_color, t1);
        let tl = to_ndc(x0, y0, surface);
        let tr = to_ndc(x0 + gw, y0, surface);
        let br = to_ndc(x0 + gw, y0 + gh, surface);
        let bl = to_ndc(x0, y0 + gh, surface);
        let half = [gw * 0.5, gh * 0.5];
        let uvs = [g.region.u0, g.region.v0, g.region.u1, g.region.v1];
        out.extend_from_slice(&[
            Vertex { pos: tl, color: c0, uv: [uvs[0], uvs[1]], rect_half_size: half, params },
            Vertex { pos: bl, color: c0, uv: [uvs[0], uvs[3]], rect_half_size: half, params },
            Vertex { pos: br, color: c1, uv: [uvs[2], uvs[3]], rect_half_size: half, params },
            Vertex { pos: tl, color: c0, uv: [uvs[0], uvs[1]], rect_half_size: half, params },
            Vertex { pos: br, color: c1, uv: [uvs[2], uvs[3]], rect_half_size: half, params },
            Vertex { pos: tr, color: c1, uv: [uvs[2], uvs[1]], rect_half_size: half, params },
        ]);
    }
}

pub(crate) fn push_rotated_shaped_line(
    out: &mut Vec<Vertex>,
    shaped: &ShapedLine,
    origin: [f32; 2],
    angle_deg: f32,
    color: [f32; 4],
    surface: SurfaceMetrics,
) {
    let rad = angle_deg.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let rot = |lx: f32, ly: f32| -> [f32; 2] {
        let rx = origin[0] + lx * cos_a - ly * sin_a;
        let ry = origin[1] + lx * sin_a + ly * cos_a;
        to_ndc(rx, ry, surface)
    };
    let params = [0.0, 0.0, 3.0, 0.0];
    for g in &shaped.glyphs {
        let gw = g.region.width as f32 * g.scale / surface.dpi;
        let gh = g.region.height as f32 * g.scale / surface.dpi;
        if gw <= 0.0 || gh <= 0.0 {
            continue;
        }
        let tl = rot(g.x, g.y);
        let tr = rot(g.x + gw, g.y);
        let br = rot(g.x + gw, g.y + gh);
        let bl = rot(g.x, g.y + gh);
        let half = [gw * 0.5, gh * 0.5];
        let uvs = [g.region.u0, g.region.v0, g.region.u1, g.region.v1];
        out.extend_from_slice(&[
            Vertex { pos: tl, color, uv: [uvs[0], uvs[1]], rect_half_size: half, params },
            Vertex { pos: bl, color, uv: [uvs[0], uvs[3]], rect_half_size: half, params },
            Vertex { pos: br, color, uv: [uvs[2], uvs[3]], rect_half_size: half, params },
            Vertex { pos: tl, color, uv: [uvs[0], uvs[1]], rect_half_size: half, params },
            Vertex { pos: br, color, uv: [uvs[2], uvs[3]], rect_half_size: half, params },
            Vertex { pos: tr, color, uv: [uvs[2], uvs[1]], rect_half_size: half, params },
        ]);
    }
}

pub(crate) fn to_ndc(x: f32, y: f32, surface: SurfaceMetrics) -> [f32; 2] {
    [(x / surface.w) * 2.0 - 1.0, 1.0 - (y / surface.h) * 2.0]
}

pub(crate) fn push_ripple_quad(
    out: &mut Vec<Vertex>,
    spec: RippleSpec,
    color: [f32; 4],
    surface: SurfaceMetrics,
) {
    let rect = spec.rect;
    if rect.width <= 0.0 || rect.height <= 0.0 || spec.ripple_radius <= 0.0 {
        return;
    }
    let u = ((spec.center.0 - rect.x) / rect.width).clamp(0.0, 1.0);
    let v = ((spec.center.1 - rect.y) / rect.height).clamp(0.0, 1.0);
    let packed = (u * 1024.0).round() * 2048.0 + (v * 1024.0).round();
    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.x + rect.width;
    let y1 = rect.y + rect.height;
    let half = [rect.width * 0.5, rect.height * 0.5];
    let params = [spec.radius, spec.ripple_radius, 4.0, packed];
    let v0 = Vertex {
        pos: to_ndc(x0, y0, surface),
        color,
        uv: [0.0, 0.0],
        rect_half_size: half,
        params,
    };
    let v1 = Vertex {
        pos: to_ndc(x1, y0, surface),
        color,
        uv: [1.0, 0.0],
        rect_half_size: half,
        params,
    };
    let v2 = Vertex {
        pos: to_ndc(x1, y1, surface),
        color,
        uv: [1.0, 1.0],
        rect_half_size: half,
        params,
    };
    let v3 = Vertex {
        pos: to_ndc(x0, y1, surface),
        color,
        uv: [0.0, 1.0],
        rect_half_size: half,
        params,
    };
    out.extend_from_slice(&[v0, v1, v2, v0, v2, v3]);
}

pub(crate) fn push_sdf_quad(
    out: &mut Vec<Vertex>,
    rect: Rect,
    color: [f32; 4],
    sdf: SdfParams,
    surface: SurfaceMetrics,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let tl = to_ndc(rect.x, rect.y, surface);
    let tr = to_ndc(rect.x + rect.width, rect.y, surface);
    let br = to_ndc(rect.x + rect.width, rect.y + rect.height, surface);
    let bl = to_ndc(rect.x, rect.y + rect.height, surface);
    let half = [rect.width * 0.5, rect.height * 0.5];
    let params = [sdf.radius, sdf.param1, sdf.mode, 0.0];
    out.extend_from_slice(&[
        Vertex {
            pos: tl,
            color,
            uv: [0.0, 0.0],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: bl,
            color,
            uv: [0.0, 1.0],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: tr,
            color,
            uv: [1.0, 0.0],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: tr,
            color,
            uv: [1.0, 0.0],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: bl,
            color,
            uv: [0.0, 1.0],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: br,
            color,
            uv: [1.0, 1.0],
            rect_half_size: half,
            params,
        },
    ]);
}

pub(crate) fn push_glyph_quad(
    out: &mut Vec<Vertex>,
    rect: Rect,
    color: [f32; 4],
    uvs: [f32; 4],
    surface: SurfaceMetrics,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let tl = to_ndc(rect.x, rect.y, surface);
    let tr = to_ndc(rect.x + rect.width, rect.y, surface);
    let br = to_ndc(rect.x + rect.width, rect.y + rect.height, surface);
    let bl = to_ndc(rect.x, rect.y + rect.height, surface);
    let half = [rect.width * 0.5, rect.height * 0.5];
    let params = [0.0, 0.0, 3.0, 0.0];
    out.extend_from_slice(&[
        Vertex {
            pos: tl,
            color,
            uv: [uvs[0], uvs[1]],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: bl,
            color,
            uv: [uvs[0], uvs[3]],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: tr,
            color,
            uv: [uvs[2], uvs[1]],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: tr,
            color,
            uv: [uvs[2], uvs[1]],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: bl,
            color,
            uv: [uvs[0], uvs[3]],
            rect_half_size: half,
            params,
        },
        Vertex {
            pos: br,
            color,
            uv: [uvs[2], uvs[3]],
            rect_half_size: half,
            params,
        },
    ]);
}

pub(crate) fn push_hairline_quad(
    out: &mut Vec<Vertex>,
    spec: HairlineSpec,
    color: [f32; 4],
    surface: SurfaceMetrics,
) {
    let dpi = surface.dpi;
    let px = 1.0 / dpi;
    let snap = |v: f32| (v * dpi).round() / dpi;
    let rect = if (spec.x1 - spec.x0).abs() >= (spec.y1 - spec.y0).abs() {
        let sx0 = snap(spec.x0.min(spec.x1));
        let sx1 = snap(spec.x0.max(spec.x1));
        let sy = snap((spec.y0 + spec.y1) * 0.5);
        Rect::new(sx0, sy, (sx1 - sx0).max(0.0), px)
    } else {
        let sx = snap((spec.x0 + spec.x1) * 0.5);
        let sy0 = snap(spec.y0.min(spec.y1));
        let sy1 = snap(spec.y0.max(spec.y1));
        Rect::new(sx, sy0, px, (sy1 - sy0).max(0.0))
    };
    push_sdf_quad(
        out,
        rect,
        color,
        SdfParams {
            radius: 0.0,
            param1: 0.0,
            mode: 0.0,
        },
        surface,
    );
}

mod rich_text;
pub(crate) use rich_text::{push_rich_text_run, RichRunParams};
