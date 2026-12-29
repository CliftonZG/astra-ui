//! Basic SDF, stroke, border, shadow, grain, and vector-primitive tessellation helpers.

use crate::tessellator::Vertex;
use crate::tessellator_effects::{
    tessellate_border_sides, tessellate_conic_gradient, tessellate_multi_linear_gradient,
};
use crate::tessellator_geom::{
    push_hairline_quad, push_sdf_quad, scale_alpha, HairlineSpec, SdfParams, SurfaceMetrics,
};
use crate::tessellator_vector::{push_circle, push_cubic_bezier, push_line_segment};
use astra_render::{ColorRgba, DrawCommand, Rect};

pub(crate) fn try_tessellate_primitive(
    cmd: &DrawCommand,
    verts: &mut Vec<Vertex>,
    opacity: f32,
    surface: SurfaceMetrics,
) -> bool {
    let mut batches_dummy = [crate::tessellator::DrawBatch {
        clip: None,
        vertices: std::mem::take(verts),
    }];
    let batches = &mut batches_dummy;
    let mut handled = true;
    match cmd {
            DrawCommand::FillRect { rect, color } => {
                push_sdf_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    *rect,
                    scale_alpha(*color, opacity),
                    SdfParams {
                        radius: 0.0,
                        param1: 0.0,
                        mode: 0.0,
                    },
                    surface,
                );
            }
            DrawCommand::RoundedRect {
                rect,
                radius,
                color,
            } => {
                push_sdf_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    *rect,
                    scale_alpha(*color, opacity),
                    SdfParams {
                        radius: *radius,
                        param1: 0.0,
                        mode: 0.0,
                    },
                    surface,
                );
            }
            DrawCommand::RoundedBorder {
                rect,
                radius,
                width,
                color,
            } => {
                push_sdf_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    *rect,
                    scale_alpha(*color, opacity),
                    SdfParams {
                        radius: *radius,
                        param1: *width,
                        mode: 1.0,
                    },
                    surface,
                );
            }
            DrawCommand::Shadow {
                rect,
                radius,
                blur,
                color,
            } => {
                let expanded = Rect::new(
                    rect.x - blur,
                    rect.y - blur,
                    rect.width + blur * 2.0,
                    rect.height + blur * 2.0,
                );
                push_sdf_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    expanded,
                    scale_alpha(*color, opacity),
                    SdfParams {
                        radius: *radius,
                        param1: *blur,
                        mode: 2.0,
                    },
                    surface,
                );
            }
            DrawCommand::SquircleRect { rect, radius, smoothing, color } => {
                push_sdf_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    *rect,
                    scale_alpha(*color, opacity),
                    SdfParams { radius: *radius, param1: smoothing.clamp(0.0, 1.0), mode: 6.0 },
                    surface,
                );
            }
            DrawCommand::BorderSides { rect, radius: _, edges } => {
                tessellate_border_sides(&mut batches.last_mut().expect("batch").vertices, *rect, *edges, opacity, surface);
            }
            DrawCommand::InnerShadow { rect, radius, blur, spread, offset: _, color } => {
                let eff_blur = (blur.max(1.0) + spread.max(0.0)).min(rect.width.min(rect.height));
                push_sdf_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    *rect,
                    scale_alpha(*color, opacity),
                    SdfParams { radius: *radius, param1: eff_blur, mode: 7.0 },
                    surface,
                );
            }
            DrawCommand::MultiLinearGradient { rect, radius, angle_deg, stops } => {
                tessellate_multi_linear_gradient(&mut batches.last_mut().expect("batch").vertices, *rect, *radius, *angle_deg, stops, opacity, surface);
            }
            DrawCommand::ConicGradient { rect, radius, center, start_angle_deg, stops } => {
                tessellate_conic_gradient(
                    &mut batches.last_mut().expect("batch").vertices,
                    *rect,
                    *radius,
                    *center,
                    *start_angle_deg,
                    stops,
                    opacity,
                    surface,
                );
            }
            DrawCommand::GrainOverlay { rect, radius, intensity, seed } => {
                let alpha = (intensity.clamp(0.0, 0.15) * opacity).max(0.0);
                if alpha > 1e-4 {
                    let tint = ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: alpha };
                    push_sdf_quad(
                        &mut batches.last_mut().expect("batch").vertices,
                        *rect,
                        scale_alpha(tint, 1.0),
                        SdfParams { radius: *radius, param1: (*seed % 1024) as f32, mode: 8.0 },
                        surface,
                    );
                }
            }
            DrawCommand::StrokeRect { rect, width, color } => {
                push_sdf_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    *rect,
                    scale_alpha(*color, opacity),
                    SdfParams {
                        radius: 0.0,
                        param1: *width,
                        mode: 1.0,
                    },
                    surface,
                );
            }
            DrawCommand::Hairline {
                x0,
                y0,
                x1,
                y1,
                color,
            } => {
                push_hairline_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    HairlineSpec {
                        x0: *x0,
                        y0: *y0,
                        x1: *x1,
                        y1: *y1,
                    },
                    scale_alpha(*color, opacity),
                    surface,
                );
            }
            DrawCommand::Line {
                start,
                end,
                width,
                color,
            } => {
                push_line_segment(
                    &mut batches.last_mut().expect("batch").vertices,
                    *start,
                    *end,
                    *width,
                    scale_alpha(*color, opacity),
                    surface,
                );
            }
            DrawCommand::CubicBezier {
                p0,
                p1,
                p2,
                p3,
                width,
                color,
            } => {
                push_cubic_bezier(
                    &mut batches.last_mut().expect("batch").vertices,
                    *p0,
                    *p1,
                    *p2,
                    *p3,
                    *width,
                    scale_alpha(*color, opacity),
                    surface,
                );
            }
            DrawCommand::Circle {
                center,
                radius,
                fill,
                stroke,
            } => {
                push_circle(
                    &mut batches.last_mut().expect("batch").vertices,
                    *center,
                    *radius,
                    *fill,
                    *stroke,
                    opacity,
                    surface,
                );
            }
        _ => handled = false,
    }
    *verts = std::mem::take(&mut batches_dummy[0].vertices);
    handled
}
