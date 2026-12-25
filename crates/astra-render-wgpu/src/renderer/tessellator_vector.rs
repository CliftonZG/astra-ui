//! Vector graph tessellation helpers (`Line`, `CubicBezier`, `Circle`) for `astra-render-wgpu`.

use crate::tessellator::Vertex;
use crate::tessellator_geom::{push_sdf_quad, scale_alpha, to_ndc, SdfParams, SurfaceMetrics};
use astra_render::{ColorRgba, Rect};

/// Tessellates an anti-aliased line segment as an oriented SDF capsule quad (`mode = 0`, `r = w/2`).
pub(crate) fn push_line_segment(
    out: &mut Vec<Vertex>,
    start: (f32, f32),
    end: (f32, f32),
    width: f32,
    color: [f32; 4],
    surface: SurfaceMetrics,
) {
    let w = width.max(0.5);
    let r = w * 0.5;
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let len = dx.hypot(dy);
    if len <= 1e-4 {
        let box_r = Rect::new(start.0 - r, start.1 - r, w, w);
        push_sdf_quad(out, box_r, color, SdfParams { radius: r, param1: 0.0, mode: 0.0 }, surface);
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    // Extend half-width past both endpoints so round SDF caps sit centered on `start` and `end`.
    let pad = 1.0_f32;
    let half_l = len * 0.5 + r + pad;
    let half_w = r + pad;
    let mx = (start.0 + end.0) * 0.5;
    let my = (start.1 + end.1) * 0.5;

    let corner = |along: f32, across: f32| {
        to_ndc(mx + ux * along + nx * across, my + uy * along + ny * across, surface)
    };
    let tl = corner(-half_l, -half_w);
    let tr = corner(half_l, -half_w);
    let br = corner(half_l, half_w);
    let bl = corner(-half_l, half_w);
    let half = [len * 0.5 + r, r];
    let uv_x = half_l / half[0].max(1e-4);
    let uv_y = half_w / half[1].max(1e-4);
    let (u0, u1) = (0.5 - 0.5 * uv_x, 0.5 + 0.5 * uv_x);
    let (v0, v1) = (0.5 - 0.5 * uv_y, 0.5 + 0.5 * uv_y);
    let params = [r, 0.0, 0.0, 0.0];
    out.extend_from_slice(&[
        Vertex { pos: tl, color, uv: [u0, v0], rect_half_size: half, params },
        Vertex { pos: bl, color, uv: [u0, v1], rect_half_size: half, params },
        Vertex { pos: tr, color, uv: [u1, v0], rect_half_size: half, params },
        Vertex { pos: tr, color, uv: [u1, v0], rect_half_size: half, params },
        Vertex { pos: bl, color, uv: [u0, v1], rect_half_size: half, params },
        Vertex { pos: br, color, uv: [u1, v1], rect_half_size: half, params },
    ]);
}

/// Adaptive cubic Bézier tessellation into smooth AA round-capped capsule segments.
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_cubic_bezier(
    out: &mut Vec<Vertex>,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    width: f32,
    color: [f32; 4],
    surface: SurfaceMetrics,
) {
    let chord = (p3.0 - p0.0).hypot(p3.1 - p0.1);
    let poly = (p1.0 - p0.0).hypot(p1.1 - p0.1)
        + (p2.0 - p1.0).hypot(p2.1 - p1.1)
        + (p3.0 - p2.0).hypot(p3.1 - p2.1);
    let steps = ((poly.max(chord) / 6.0).ceil() as usize).clamp(8, 48);
    let mut prev = p0;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        let u2 = u * u;
        let t2 = t * t;
        let x = u2 * u * p0.0 + 3.0 * u2 * t * p1.0 + 3.0 * u * t2 * p2.0 + t2 * t * p3.0;
        let y = u2 * u * p0.1 + 3.0 * u2 * t * p1.1 + 3.0 * u * t2 * p2.1 + t2 * t * p3.1;
        let next = (x, y);
        push_line_segment(out, prev, next, width, color, surface);
        prev = next;
    }
}

/// Tessellates an anti-aliased circle with optional fill and/or stroke ring.
pub(crate) fn push_circle(
    out: &mut Vec<Vertex>,
    center: (f32, f32),
    radius: f32,
    fill: Option<ColorRgba>,
    stroke: Option<(f32, ColorRgba)>,
    opacity: f32,
    surface: SurfaceMetrics,
) {
    if radius <= 0.0 {
        return;
    }
    let rect = Rect::new(center.0 - radius, center.1 - radius, radius * 2.0, radius * 2.0);
    if let Some(c) = fill {
        push_sdf_quad(
            out,
            rect,
            scale_alpha(c, opacity),
            SdfParams { radius, param1: 0.0, mode: 0.0 },
            surface,
        );
    }
    if let Some((w, c)) = stroke {
        if w > 0.0 {
            push_sdf_quad(
                out,
                rect,
                scale_alpha(c, opacity),
                SdfParams { radius, param1: w, mode: 1.0 },
                surface,
            );
        }
    }
}
