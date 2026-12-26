//! Metal vertex emitters for backdrops, ripples, linear gradients, and rounded images.

use super::color_to_linear;
use crate::encoders::draw::{push_metal_quad, push_metal_quad_styled};
use crate::pipelines::glass::{push_metal_glass_quad, MetalGlassVertex};
use crate::pipelines::gradient::MetalGradientVertex;
use crate::pipelines::image::MetalImageVertex;
use crate::pipelines::quad::MetalQuadInstance;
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
fn rect_to_ndc(rect: Rect, viewport: (f32, f32)) -> [f32; 4] {
    let vw = viewport.0.max(1.0);
    let vh = viewport.1.max(1.0);
    [
        (rect.x / vw) * 2.0 - 1.0,
        1.0 - (rect.y / vh) * 2.0,
        ((rect.x + rect.width) / vw) * 2.0 - 1.0,
        1.0 - ((rect.y + rect.height) / vh) * 2.0,
    ]
}

/// Emits resolved [`BackdropMaterial`] quads (solid, tinted + rim, frosted/liquid glass + rim).
pub(crate) fn encode_backdrop(
    out: &mut Vec<MetalQuadInstance>,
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

/// Emits 1 instanced descriptor for an SDF-clipped radial ripple inside `rect`.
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
    out.push(MetalRippleVertex {
        rect_ndc: rect_to_ndc(rect, viewport),
        color: [color.r, color.g, color.b, color.a],
        half_size: [rect.width * 0.5, rect.height * 0.5],
        center_uv,
        params: [radius, ripple_radius],
    });
}

/// Emits 1 instanced descriptor for a rounded linear gradient quad.
pub(crate) fn encode_gradient(
    out: &mut Vec<MetalGradientVertex>,
    rect: Rect,
    radius: f32,
    angle_deg: f32,
    s: ColorRgba,
    e: ColorRgba,
    viewport: (f32, f32),
) {
    out.push(MetalGradientVertex {
        rect_ndc: rect_to_ndc(rect, viewport),
        start_color: [s.r, s.g, s.b, s.a],
        end_color: [e.r, e.g, e.b, e.a],
        half_size: [rect.width * 0.5, rect.height * 0.5],
        params: [radius, angle_deg.to_radians()],
    });
}

/// Emits 1 instanced descriptor for a rounded radial gradient quad (reuses the gradient pipeline
/// by encoding `-(radius + 1.0)` in `params.x` and `gradient_radius` in `params.y`).
pub(crate) fn encode_radial_gradient(
    out: &mut Vec<MetalGradientVertex>,
    rect: Rect,
    radius: f32,
    gradient_radius: f32,
    inner: ColorRgba,
    outer: ColorRgba,
    viewport: (f32, f32),
) {
    out.push(MetalGradientVertex {
        rect_ndc: rect_to_ndc(rect, viewport),
        start_color: [inner.r, inner.g, inner.b, inner.a],
        end_color: [outer.r, outer.g, outer.b, outer.a],
        half_size: [rect.width * 0.5, rect.height * 0.5],
        params: [-(radius.max(0.0) + 1.0), gradient_radius.max(1.0)],
    });
}

/// Emits 1 instanced descriptor for a rounded/solid image blit quad.
pub(crate) fn encode_image(
    out: &mut Vec<MetalImageVertex>,
    rect: Rect,
    radius: f32,
    c: ColorRgba,
    viewport: (f32, f32),
) {
    out.push(MetalImageVertex {
        rect_ndc: rect_to_ndc(rect, viewport),
        tint: [c.r, c.g, c.b, c.a],
        half_size: [rect.width * 0.5, rect.height * 0.5],
        radius,
    });
}
