//! Backdrop surface, gradient, chamfer, and border-side helpers for [`crate::tessellator`].

use crate::glass::{push_glass_quad, GlassVertex};
use crate::tessellator::Vertex;
use crate::tessellator_geom::{
    push_ripple_quad, push_sdf_quad, scale_alpha, RippleSpec, SdfParams, SurfaceMetrics,
};
use crate::tessellator_vector::push_line_segment;
use astra_render::{BackdropMaterial, ColorRgba, EffectPolicy, EffectQuality, Rect};

#[allow(clippy::too_many_arguments)]
pub(crate) fn tessellate_backdrop_surface(
    verts: &mut Vec<Vertex>,
    glass_verts: &mut Vec<GlassVertex>,
    seen_glass: &mut bool,
    rect: Rect,
    radius: f32,
    material: &BackdropMaterial,
    policy: EffectPolicy,
    effect_quality: EffectQuality,
    opacity: f32,
    surface: SurfaceMetrics,
) {
    let w = surface.w;
    let h = surface.h;
    let dpi = surface.dpi;
    match material.resolve_for(effect_quality, policy) {
        BackdropMaterial::Solid { color } => {
            push_sdf_quad(
                verts,
                rect,
                scale_alpha(color, opacity),
                SdfParams {
                    radius,
                    param1: 0.0,
                    mode: 0.0,
                },
                surface,
            );
        }
        BackdropMaterial::Tinted {
            tint,
            opacity: t_op,
        } => {
            let col = ColorRgba {
                r: tint.r,
                g: tint.g,
                b: tint.b,
                a: t_op.clamp(0.0, 1.0) * opacity,
            };
            push_sdf_quad(
                verts,
                rect,
                scale_alpha(col, 1.0),
                SdfParams {
                    radius,
                    param1: 0.0,
                    mode: 0.0,
                },
                surface,
            );
            push_sdf_quad(
                verts,
                rect,
                scale_alpha(
                    ColorRgba {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 0.14,
                    },
                    opacity,
                ),
                SdfParams {
                    radius,
                    param1: 1.0,
                    mode: 1.0,
                },
                surface,
            );
        }
        BackdropMaterial::Frosted {
            tint,
            saturation,
            rim_light,
            blur_radius,
        } => {
            *seen_glass = true;
            push_glass_quad(
                glass_verts,
                rect,
                [w, h],
                scale_alpha(tint, opacity),
                [radius, 0.0, 0.0, rim_light],
                [12.0, saturation, 0.0, blur_radius * dpi],
            );
        }
        BackdropMaterial::LiquidGlass {
            tint,
            refraction,
            dispersion,
            rim_light,
            thickness,
            saturation,
            blur_radius,
        } => {
            *seen_glass = true;
            push_glass_quad(
                glass_verts,
                rect,
                [w, h],
                scale_alpha(tint, opacity),
                [radius, refraction * dpi, dispersion * dpi, rim_light],
                [thickness, saturation, 1.0, blur_radius * dpi],
            );
        }
        BackdropMaterial::CustomShader { tint, .. } => {
            push_sdf_quad(
                verts,
                rect,
                scale_alpha(tint, opacity),
                SdfParams {
                    radius,
                    param1: 0.0,
                    mode: 0.0,
                },
                surface,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn tessellate_radial_gradient(
    verts: &mut Vec<Vertex>,
    rect: Rect,
    radius: f32,
    center: (f32, f32),
    gradient_radius: f32,
    inner_color: ColorRgba,
    outer_color: ColorRgba,
    opacity: f32,
    surface: SurfaceMetrics,
) {
    let outer = scale_alpha(outer_color, opacity);
    if outer[3] > 0.0 {
        push_sdf_quad(
            verts,
            rect,
            outer,
            SdfParams {
                radius,
                param1: 0.0,
                mode: 0.0,
            },
            surface,
        );
    }
    let inner = scale_alpha(inner_color, opacity);
    if inner[3] > 0.0 && gradient_radius > 0.0 {
        let start = verts.len();
        push_ripple_quad(
            verts,
            RippleSpec {
                rect,
                radius,
                center,
                ripple_radius: gradient_radius,
            },
            inner,
            surface,
        );
        for v in &mut verts[start..] {
            v.params[2] = 5.0;
        }
    }
}

pub(crate) fn tessellate_chamfer_rect(
    verts: &mut Vec<Vertex>,
    rect: Rect,
    cut: f32,
    color: ColorRgba,
    opacity: f32,
    surface: SurfaceMetrics,
) {
    let c = scale_alpha(color, opacity);
    let k = cut.max(0.0).min(rect.width.min(rect.height) * 0.5);
    let params = SdfParams {
        radius: 0.0,
        param1: 0.0,
        mode: 0.0,
    };
    if k <= 0.5 {
        push_sdf_quad(verts, rect, c, params, surface);
    } else {
        push_sdf_quad(
            verts,
            Rect::new(rect.x, rect.y + k, rect.width, (rect.height - 2.0 * k).max(0.0)),
            c,
            params,
            surface,
        );
        let steps = k.ceil() as i32;
        for i in 0..steps {
            let inset = (k - i as f32).max(0.0);
            let w = (rect.width - 2.0 * inset).max(0.0);
            let x = rect.x + inset;
            push_sdf_quad(verts, Rect::new(x, rect.y + i as f32, w, 1.0), c, params, surface);
            push_sdf_quad(
                verts,
                Rect::new(x, rect.y + rect.height - 1.0 - i as f32, w, 1.0),
                c,
                params,
                surface,
            );
        }
    }
}

pub(crate) fn tessellate_border_sides(
    verts: &mut Vec<Vertex>,
    rect: Rect,
    edges: astra_render::BorderEdges,
    opacity: f32,
    surface: SurfaceMetrics,
) {
    let flat = SdfParams {
        radius: 0.0,
        param1: 0.0,
        mode: 0.0,
    };
    let (tw, tc) = edges.top;
    let (rw, rc) = edges.right;
    let (bw, bc) = edges.bottom;
    let (lw, lc) = edges.left;
    if tw > 0.0 {
        push_sdf_quad(verts, Rect::new(rect.x, rect.y, rect.width, tw), scale_alpha(tc, opacity), flat, surface);
    }
    if bw > 0.0 {
        push_sdf_quad(verts, Rect::new(rect.x, rect.y + rect.height - bw, rect.width, bw), scale_alpha(bc, opacity), flat, surface);
    }
    if lw > 0.0 {
        push_sdf_quad(verts, Rect::new(rect.x, rect.y + tw, lw, (rect.height - tw - bw).max(0.0)), scale_alpha(lc, opacity), flat, surface);
    }
    if rw > 0.0 {
        push_sdf_quad(verts, Rect::new(rect.x + rect.width - rw, rect.y + tw, rw, (rect.height - tw - bw).max(0.0)), scale_alpha(rc, opacity), flat, surface);
    }
}

pub(crate) fn tessellate_multi_linear_gradient(
    verts: &mut Vec<Vertex>,
    rect: Rect,
    radius: f32,
    angle_deg: f32,
    stops: &[astra_render::GradientStop],
    opacity: f32,
    surface: SurfaceMetrics,
) {
    let steps = 16usize;
    let vertical = (angle_deg.rem_euclid(180.0) - 90.0).abs() < 45.0;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let c = scale_alpha(astra_render::sample_gradient_stops(stops, (t0 + t1) * 0.5), opacity);
        let slice = if vertical {
            Rect::new(rect.x, rect.y + rect.height * t0, rect.width, rect.height * (t1 - t0) + 0.5)
        } else {
            Rect::new(rect.x + rect.width * t0, rect.y, rect.width * (t1 - t0) + 0.5, rect.height)
        };
        let r = if i == 0 || i + 1 == steps { radius * 0.5 } else { 0.0 };
        push_sdf_quad(verts, slice, c, SdfParams { radius: r, param1: 0.0, mode: 0.0 }, surface);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn tessellate_conic_gradient(
    verts: &mut Vec<Vertex>,
    rect: Rect,
    _radius: f32,
    center: (f32, f32),
    start_angle_deg: f32,
    stops: &[astra_render::GradientStop],
    opacity: f32,
    surface: SurfaceMetrics,
) {
    let segments = 36usize;
    let r = (rect.width.min(rect.height) * 0.5).max(1.0);
    let inner_r = r * 0.62;
    let start_rad = start_angle_deg.to_radians();
    let stroke_w = (r - inner_r).max(1.5);
    let mid_r = (r + inner_r) * 0.5;
    for i in 0..segments {
        let t0 = i as f32 / segments as f32;
        let t1 = (i + 1) as f32 / segments as f32;
        let a0 = start_rad + t0 * std::f32::consts::TAU;
        let a1 = start_rad + t1 * std::f32::consts::TAU;
        let p0 = (center.0 + a0.cos() * mid_r, center.1 + a0.sin() * mid_r);
        let p1 = (center.0 + a1.cos() * mid_r, center.1 + a1.sin() * mid_r);
        let c = scale_alpha(astra_render::sample_gradient_stops(stops, (t0 + t1) * 0.5), opacity);
        push_line_segment(verts, p0, p1, stroke_w, c, surface);
    }
}
