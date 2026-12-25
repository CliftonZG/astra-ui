//! Vector graph and physical-pixel hairline tessellation helpers for `astra-render-metal`.

use crate::encoders::draw::{push_metal_quad, push_metal_quad_styled};
use crate::pipelines::quad::MetalQuadVertex;
use astra_render::{ColorRgba, Rect};

#[inline]
fn to_ndc(x: f32, y: f32, viewport: (f32, f32)) -> [f32; 2] {
    let vw = viewport.0.max(1.0);
    let vh = viewport.1.max(1.0);
    [(x / vw) * 2.0 - 1.0, 1.0 - (y / vh) * 2.0]
}

/// Pushes a crisp physical-1px-snapped `Hairline` quad (`1.0 / scale_factor`).
pub fn push_metal_hairline(
    out: &mut Vec<MetalQuadVertex>,
    start: (f32, f32),
    end: (f32, f32),
    viewport: (f32, f32),
    scale_factor: f32,
    color: ColorRgba,
) {
    let (x0, y0) = start;
    let (x1, y1) = end;
    let dpi = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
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
    push_metal_quad(out, rect, viewport, color, 0.0);
}

/// Tessellates an anti-aliased line segment as an oriented SDF capsule quad.
pub fn push_metal_line_segment(
    out: &mut Vec<MetalQuadVertex>,
    start: (f32, f32),
    end: (f32, f32),
    width: f32,
    viewport: (f32, f32),
    color: ColorRgba,
) {
    let w = width.max(0.5);
    let r = w * 0.5;
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let len = dx.hypot(dy);
    if len <= 1e-4 {
        let box_r = Rect::new(start.0 - r, start.1 - r, w, w);
        push_metal_quad(out, box_r, viewport, color, r);
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;
    let pad = 1.0_f32;
    let half_l = len * 0.5 + r + pad;
    let half_w = r + pad;
    let mx = (start.0 + end.0) * 0.5;
    let my = (start.1 + end.1) * 0.5;

    let corner = |along: f32, across: f32| {
        to_ndc(
            mx + ux * along + nx * across,
            my + uy * along + ny * across,
            viewport,
        )
    };
    let tl = corner(-half_l, -half_w);
    let tr = corner(half_l, -half_w);
    let br = corner(half_l, half_w);
    let bl = corner(-half_l, half_w);
    let half_size = [len * 0.5 + r, r];
    let uv_x = half_l / half_size[0].max(1e-4);
    let uv_y = half_w / half_size[1].max(1e-4);
    let (u0, u1) = (0.5 - 0.5 * uv_x, 0.5 + 0.5 * uv_x);
    let (v0, v1) = (0.5 - 0.5 * uv_y, 0.5 + 0.5 * uv_y);
    let rgba = [color.r, color.g, color.b, color.a];
    let mk = |pos, local_uv| MetalQuadVertex {
        pos,
        local_uv,
        color: rgba,
        half_size,
        radius: r,
        border_width: 0.0,
    };
    out.extend_from_slice(&[
        mk(tl, [u0, v0]),
        mk(tr, [u1, v0]),
        mk(bl, [u0, v1]),
        mk(tr, [u1, v0]),
        mk(br, [u1, v1]),
        mk(bl, [u0, v1]),
    ]);
}

/// Adaptive cubic Bézier tessellation into smooth AA round-capped capsule segments.
#[allow(clippy::too_many_arguments)]
pub fn push_metal_cubic_bezier(
    out: &mut Vec<MetalQuadVertex>,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    width: f32,
    viewport: (f32, f32),
    color: ColorRgba,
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
        push_metal_line_segment(out, prev, next, width, viewport, color);
        prev = next;
    }
}

/// Tessellates an anti-aliased circle with optional fill and/or stroke ring.
pub fn push_metal_circle(
    out: &mut Vec<MetalQuadVertex>,
    center: (f32, f32),
    radius: f32,
    fill: Option<ColorRgba>,
    stroke: Option<(f32, ColorRgba)>,
    viewport: (f32, f32),
) {
    if radius <= 0.0 {
        return;
    }
    let rect = Rect::new(
        center.0 - radius,
        center.1 - radius,
        radius * 2.0,
        radius * 2.0,
    );
    if let Some(c) = fill {
        push_metal_quad(out, rect, viewport, c, radius);
    }
    if let Some((w, c)) = stroke {
        if w > 0.0 {
            push_metal_quad_styled(out, rect, viewport, c, radius, w);
        }
    }
}

/// Tessellates a crisp diagnostic wavy squiggle underline beneath a text span.
pub fn push_metal_wavy_underline(
    out: &mut Vec<MetalQuadVertex>,
    x0: f32,
    y: f32,
    width: f32,
    viewport: (f32, f32),
    color: ColorRgba,
) {
    if width <= 0.5 {
        return;
    }
    let step = 3.0_f32;
    let amp = 1.3_f32;
    let mut x = x0;
    let end_x = x0 + width;
    let mut up = true;
    while x < end_x {
        let next_x = (x + step).min(end_x);
        let y0 = if up { y + amp } else { y - amp };
        let y1 = if up { y - amp } else { y + amp };
        push_metal_line_segment(out, (x, y0), (next_x, y1), 1.2, viewport, color);
        x = next_x;
        up = !up;
    }
}
