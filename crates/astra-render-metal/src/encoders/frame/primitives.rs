//! Metal vertex emitters for backdrops, ripples, linear gradients, and rounded images.

use super::color_to_linear;
use crate::encoders::draw::{push_metal_quad, push_metal_quad_styled};
use crate::pipelines::glass::{push_metal_glass_quad, MetalGlassVertex};
use crate::pipelines::gradient::MetalGradientVertex;
use crate::pipelines::image::MetalImageVertex;
use crate::pipelines::quad::MetalQuadVertex;
use crate::pipelines::ripple::MetalRippleVertex;
use astra_render::{BackdropMaterial, ColorRgba, Rect};

/// Emits a `MetalGlassVertex` quad if `resolved` is `Frosted` or `LiquidGlass`; returns `false`
/// for non-glass materials so callers fall back to [`encode_backdrop`].
pub(crate) fn try_encode_glass_backdrop(
    out: &mut Vec<MetalGlassVertex>,
    rect: Rect,
    radius: f32,
    resolved: BackdropMaterial,
    opacity: f32,
    dpi: f32,
    viewport: (f32, f32),
) -> bool {
    match resolved {
        BackdropMaterial::Frosted {
            tint,
            blur_radius,
            saturation,
            rim_light,
        } => {
            let c = color_to_linear(tint, opacity);
            push_metal_glass_quad(
                out,
                rect,
                viewport,
                [c.r, c.g, c.b, c.a],
                [radius, 0.0, 0.0, rim_light],
                [12.0, saturation, 0.0, blur_radius * dpi],
            );
            true
        }
        BackdropMaterial::LiquidGlass {
            tint,
            blur_radius,
            refraction,
            dispersion,
            saturation,
            rim_light,
            thickness,
        } => {
            let c = color_to_linear(tint, opacity);
            push_metal_glass_quad(
                out,
                rect,
                viewport,
                [c.r, c.g, c.b, c.a],
                [radius, refraction * dpi, dispersion * dpi, rim_light],
                [thickness, saturation, 1.0, blur_radius * dpi],
            );
            true
        }
        _ => false,
    }
}

#[inline]
fn to_ndc(x: f32, y: f32, viewport: (f32, f32)) -> [f32; 2] {
    let vw = viewport.0.max(1.0);
    let vh = viewport.1.max(1.0);
    [(x / vw) * 2.0 - 1.0, 1.0 - (y / vh) * 2.0]
}

/// Emits resolved [`BackdropMaterial`] quads (solid, tinted + rim, frosted/liquid glass + rim).
pub(crate) fn encode_backdrop(
    out: &mut Vec<MetalQuadVertex>,
    rect: Rect,
    radius: f32,
    resolved: BackdropMaterial,
    opacity: f32,
    viewport: (f32, f32),
) {
    match resolved {
        BackdropMaterial::Solid { color } => {
            push_metal_quad(out, rect, viewport, color_to_linear(color, opacity), radius);
        }
        BackdropMaterial::Tinted { tint, opacity: t_op } => {
            let col = ColorRgba { r: tint.r, g: tint.g, b: tint.b, a: t_op.clamp(0.0, 1.0) };
            push_metal_quad(out, rect, viewport, color_to_linear(col, opacity), radius);
            let rim = ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 0.14 };
            push_metal_quad_styled(out, rect, viewport, color_to_linear(rim, opacity), radius, 1.0);
        }
        BackdropMaterial::Frosted { tint, rim_light, .. }
        | BackdropMaterial::LiquidGlass { tint, rim_light, .. } => {
            let glass = ColorRgba { r: tint.r, g: tint.g, b: tint.b, a: tint.a.max(0.72) };
            push_metal_quad(out, rect, viewport, color_to_linear(glass, opacity), radius);
            if rim_light > 0.01 {
                let rim = ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: (rim_light * 0.35).clamp(0.0, 0.6) };
                push_metal_quad_styled(out, rect, viewport, color_to_linear(rim, opacity), radius, 1.0);
            }
        }
        BackdropMaterial::CustomShader { tint, .. } => {
            push_metal_quad(out, rect, viewport, color_to_linear(tint, opacity), radius);
        }
    }
}

/// Emits 6 vertices for an SDF-clipped radial ripple inside `rect`.
pub(crate) fn encode_ripple(
    out: &mut Vec<MetalRippleVertex>,
    rect: Rect,
    radius: f32,
    center: (f32, f32),
    ripple_radius: f32,
    color: ColorRgba,
    viewport: (f32, f32),
) {
    if rect.width <= 0.0 || rect.height <= 0.0 || ripple_radius <= 0.0 {
        return;
    }
    let center_uv = [
        ((center.0 - rect.x) / rect.width).clamp(0.0, 1.0),
        ((center.1 - rect.y) / rect.height).clamp(0.0, 1.0),
    ];
    let hs = [rect.width * 0.5, rect.height * 0.5];
    let rgba = [color.r, color.g, color.b, color.a];
    let params = [radius, ripple_radius];
    let mk = |pos, local_uv| MetalRippleVertex {
        pos,
        local_uv,
        color: rgba,
        half_size: hs,
        center_uv,
        params,
    };
    let tl = to_ndc(rect.x, rect.y, viewport);
    let tr = to_ndc(rect.x + rect.width, rect.y, viewport);
    let bl = to_ndc(rect.x, rect.y + rect.height, viewport);
    let br = to_ndc(rect.x + rect.width, rect.y + rect.height, viewport);
    out.extend_from_slice(&[
        mk(tl, [0.0, 0.0]), mk(tr, [1.0, 0.0]), mk(bl, [0.0, 1.0]),
        mk(tr, [1.0, 0.0]), mk(br, [1.0, 1.0]), mk(bl, [0.0, 1.0]),
    ]);
}

/// Emits 6 vertices for a rounded linear gradient quad.
pub(crate) fn encode_gradient(
    out: &mut Vec<MetalGradientVertex>,
    rect: Rect,
    radius: f32,
    angle_deg: f32,
    s: ColorRgba,
    e: ColorRgba,
    viewport: (f32, f32),
) {
    let hs = [rect.width * 0.5, rect.height * 0.5];
    let params = [radius, angle_deg.to_radians()];
    let mk = |pos, local_uv| MetalGradientVertex {
        pos,
        local_uv,
        start_color: [s.r, s.g, s.b, s.a],
        end_color: [e.r, e.g, e.b, e.a],
        half_size: hs,
        params,
    };
    let tl = to_ndc(rect.x, rect.y, viewport);
    let tr = to_ndc(rect.x + rect.width, rect.y, viewport);
    let bl = to_ndc(rect.x, rect.y + rect.height, viewport);
    let br = to_ndc(rect.x + rect.width, rect.y + rect.height, viewport);
    out.extend_from_slice(&[
        mk(tl, [0.0, 0.0]), mk(tr, [1.0, 0.0]), mk(bl, [0.0, 1.0]),
        mk(tr, [1.0, 0.0]), mk(br, [1.0, 1.0]), mk(bl, [0.0, 1.0]),
    ]);
}

/// Emits 6 vertices for a rounded/solid image blit quad.
pub(crate) fn encode_image(
    out: &mut Vec<MetalImageVertex>,
    rect: Rect,
    radius: f32,
    c: ColorRgba,
    viewport: (f32, f32),
) {
    let hs = [rect.width * 0.5, rect.height * 0.5];
    let mk = |pos, uv| MetalImageVertex {
        pos,
        uv,
        local_uv: uv,
        tint: [c.r, c.g, c.b, c.a],
        half_size: hs,
        radius,
    };
    let tl = to_ndc(rect.x, rect.y, viewport);
    let tr = to_ndc(rect.x + rect.width, rect.y, viewport);
    let bl = to_ndc(rect.x, rect.y + rect.height, viewport);
    let br = to_ndc(rect.x + rect.width, rect.y + rect.height, viewport);
    out.extend_from_slice(&[
        mk(tl, [0.0, 0.0]), mk(tr, [1.0, 0.0]), mk(bl, [0.0, 1.0]),
        mk(tr, [1.0, 0.0]), mk(br, [1.0, 1.0]), mk(bl, [0.0, 1.0]),
    ]);
}
