//! Converts `astra_render::DisplayList` commands into clip-batched SDF + glyph-atlas vertices.

use crate::glass::{push_glass_quad, GlassBatch};
use crate::backend::video_pass::VideoDrawCmd;
use crate::image_pipeline::{push_image_quad, ImageDrawBatch};
pub use crate::tessellator_geom::srgb_to_linear;
use crate::tessellator_geom::{
    map_text_style, push_glyph_quad, push_gradient_quad, push_hairline_quad, push_rich_text_run,
    push_ripple_quad, push_sdf_quad, push_shaped_line, scale_alpha, GradientSpec, HairlineSpec,
    RichRunParams, RippleSpec, SdfParams, SurfaceMetrics,
};
use crate::tessellator_vector::{push_circle, push_cubic_bezier, push_line_segment};
use astra_render::{
    BackdropMaterial, ColorRgba, DisplayList, DrawCommand, EffectQuality, Rect, TextAlign,
};
use astra_text::{FontStyle, TextEngine, VectorIcon};
use bytemuck::{Pod, Zeroable};

/// Interleaved GPU vertex matching `shader.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub color: [f32; 4],
    pub uv: [f32; 2],
    pub rect_half_size: [f32; 2],
    /// `(radius, border_width_or_blur, mode, unused)`
    /// `mode`: `0 = rounded fill`, `1 = rounded border`, `2 = shadow`, `3 = glyph atlas`.
    pub params: [f32; 4],
}

impl Vertex {
    /// Vertex buffer layout matching `shader.wgsl`.
    #[must_use]
    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 8,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 24,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 40,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

/// Contiguous range of vertices sharing the same hardware scissor clip rectangle.
#[derive(Debug, Clone)]
pub struct DrawBatch {
    pub clip: Option<Rect>,
    pub vertices: Vec<Vertex>,
}

/// Painter-ordered draw operation within a pre-glass or post-glass phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchOp {
    /// Draw geometry batch at this index inside `pre_glass` / `post_glass`.
    Geometry(usize),
    /// Draw image batch at this index inside `pre_glass_images` / `images`.
    Image(usize),
}

/// Painter-ordered output of [`tessellate_display_list_with_effects`].
#[derive(Debug, Clone, Default)]
pub struct TessellatedLayer {
    /// UI commands emitted *before* any glass surface (e.g., drop shadows underneath glass).
    pub pre_glass: Vec<DrawBatch>,
    /// Frosted / Liquid Glass backdrop surfaces.
    pub glass: Vec<GlassBatch>,
    /// UI commands emitted *after* glass surfaces (crisp text, inputs, borders on top of glass).
    pub post_glass: Vec<DrawBatch>,
    /// Rounded-corner RGBA8 image quads emitted *before* any glass surface (backdrop images).
    pub pre_glass_images: Vec<ImageDrawBatch>,
    /// Rounded-corner RGBA8 image quads emitted *after* glass surfaces (or when no glass is active).
    pub images: Vec<ImageDrawBatch>,
    /// Exact interleaved painter order for `pre_glass` + `pre_glass_images`.
    pub pre_order: Vec<BatchOp>,
    /// Exact interleaved painter order for `post_glass` + `images`.
    pub post_order: Vec<BatchOp>,
    /// Video surfaces emitted via [`DrawCommand::VideoSurface`].
    pub videos: Vec<VideoDrawCmd>,
}

/// Tessellates a [`DisplayList`] into clip-grouped SDF & Swash glyph-atlas draw batches
/// (defaulting to [`EffectQuality::Balanced`]).
pub fn tessellate_display_list(
    list: &DisplayList,
    surface_w: f32,
    surface_h: f32,
    scale_factor: f32,
    text_engine: &mut TextEngine,
    text_style: FontStyle,
) -> Vec<DrawBatch> {
    let mut layer = tessellate_display_list_with_effects(
        list,
        surface_w,
        surface_h,
        scale_factor,
        text_engine,
        text_style,
        EffectQuality::Balanced,
    );
    layer.pre_glass.extend(layer.post_glass);
    layer.pre_glass
}

/// Tessellates a [`DisplayList`] into painter-ordered `pre_glass` / `glass` / `post_glass` batches.
pub fn tessellate_display_list_with_effects(
    list: &DisplayList,
    surface_w: f32,
    surface_h: f32,
    scale_factor: f32,
    text_engine: &mut TextEngine,
    text_style: FontStyle,
    effect_quality: EffectQuality,
) -> TessellatedLayer {
    let w = surface_w.max(1.0);
    let h = surface_h.max(1.0);
    let dpi = astra_render::PixelScale::new(scale_factor, 1.).factor();
    let surface = SurfaceMetrics { w, h, dpi };
    let mut clip_stack: Vec<Rect> = Vec::new();
    let mut opacity_stack: Vec<f32> = vec![1.0];
    let mut pre_batches: Vec<DrawBatch> = vec![DrawBatch {
        clip: None,
        vertices: Vec::new(),
    }];
    let mut post_batches: Vec<DrawBatch> = vec![DrawBatch {
        clip: None,
        vertices: Vec::with_capacity(list.len() * 6),
    }];
    let mut seen_glass = false;
    let mut glass_batches: Vec<GlassBatch> = vec![GlassBatch {
        clip: None,
        vertices: Vec::new(),
    }];
    let mut pre_image_batches: Vec<ImageDrawBatch> = Vec::new();
    let mut image_batches: Vec<ImageDrawBatch> = Vec::new();
    let mut pre_order: Vec<BatchOp> = vec![BatchOp::Geometry(0)];
    let mut post_order: Vec<BatchOp> = vec![BatchOp::Geometry(0)];
    let mut video_cmds: Vec<VideoDrawCmd> = Vec::new();

    for cmd in &list.commands {
        let opacity = *opacity_stack.last().unwrap_or(&1.0);
        let batches = if seen_glass {
            &mut post_batches
        } else {
            &mut pre_batches
        };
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
            DrawCommand::LinearGradient {
                rect,
                radius,
                angle_deg,
                start_color,
                end_color,
            } => {
                push_gradient_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    GradientSpec {
                        rect: *rect,
                        radius: *radius,
                        angle_deg: *angle_deg,
                        start_color: scale_alpha(*start_color, opacity),
                        end_color: scale_alpha(*end_color, opacity),
                    },
                    surface,
                );
            }
            DrawCommand::RadialGradient {
                rect,
                radius,
                center,
                gradient_radius,
                inner_color,
                outer_color,
            } => {
                let outer = scale_alpha(*outer_color, opacity);
                let verts = &mut batches.last_mut().expect("batch").vertices;
                if outer[3] > 0.0 {
                    push_sdf_quad(
                        verts,
                        *rect,
                        outer,
                        SdfParams {
                            radius: *radius,
                            param1: 0.0,
                            mode: 0.0,
                        },
                        surface,
                    );
                }
                let inner = scale_alpha(*inner_color, opacity);
                if inner[3] > 0.0 && *gradient_radius > 0.0 {
                    let start = verts.len();
                    push_ripple_quad(
                        verts,
                        RippleSpec {
                            rect: *rect,
                            radius: *radius,
                            center: *center,
                            ripple_radius: *gradient_radius,
                        },
                        inner,
                        surface,
                    );
                    for v in &mut verts[start..] {
                        v.params[2] = 5.0;
                    }
                }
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
            DrawCommand::GradientMask { .. } => {}
            DrawCommand::PathFill { path, fill_rule: _, color } => {
                let verts = &mut batches.last_mut().expect("batch").vertices;
                let c = scale_alpha(*color, opacity);
                for (a, b) in path.flatten(12) {
                    push_line_segment(verts, a, b, 1.5, c, surface);
                }
            }
            DrawCommand::PathStroke { path, width, cap: _, join: _, color } => {
                let verts = &mut batches.last_mut().expect("batch").vertices;
                let c = scale_alpha(*color, opacity);
                for (a, b) in path.flatten(12) {
                    push_line_segment(verts, a, b, *width, c, surface);
                }
            }
            DrawCommand::PushLayerBlend { layer_id: _, opacity: op, blend_mode: _ } => {
                opacity_stack.push((opacity * op.clamp(0.0, 1.0)).clamp(0.0, 1.0));
            }
            DrawCommand::ChamferRect { rect, cut, color } => {
                let c = scale_alpha(*color, opacity);
                let k = cut.max(0.0).min(rect.width.min(rect.height) * 0.5);
                let verts = &mut batches.last_mut().expect("batch").vertices;
                let params = SdfParams {
                    radius: 0.0,
                    param1: 0.0,
                    mode: 0.0,
                };
                if k <= 0.5 {
                    push_sdf_quad(verts, *rect, c, params, surface);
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
            DrawCommand::GradientTextRun {
                rect,
                text,
                font_size,
                start_color,
                end_color,
                ..
            } => {
                let c0 = scale_alpha(*start_color, opacity);
                let c1 = scale_alpha(*end_color, opacity);
                let shaped = text_engine.shape_line_cached(text, text_style, *font_size, dpi);
                let out = &mut batches.last_mut().expect("batch").vertices;
                super::tessellator_geom::push_gradient_shaped_line(
                    out,
                    &shaped,
                    (rect.x, rect.y + *font_size),
                    c0,
                    c1,
                    surface,
                );
            }
            DrawCommand::RotatedTextRun {
                origin,
                angle_deg,
                text,
                font_size,
                color,
                ..
            } => {
                let c = scale_alpha(*color, opacity);
                let shaped = text_engine.shape_line_cached(text, text_style, *font_size, dpi);
                let out = &mut batches.last_mut().expect("batch").vertices;
                super::tessellator_geom::push_rotated_shaped_line(
                    out,
                    &shaped,
                    *origin,
                    *angle_deg,
                    c,
                    surface,
                );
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
            DrawCommand::TextRun {
                origin,
                text,
                font_size,
                color,
            } => {
                let c = scale_alpha(*color, opacity);
                let shaped = text_engine.shape_line_cached(text, text_style, *font_size, dpi);
                let out = &mut batches.last_mut().expect("batch").vertices;
                push_shaped_line(out, &shaped, *origin, c, surface);
            }
            DrawCommand::PushClip { rect } => {
                let next_clip = match clip_stack.last() {
                    Some(prev) => prev.intersect(*rect).unwrap_or_default(),
                    None => *rect,
                };
                clip_stack.push(next_clip);
                let pre_idx = pre_batches.len();
                pre_batches.push(DrawBatch {
                    clip: Some(next_clip),
                    vertices: Vec::new(),
                });
                pre_order.push(BatchOp::Geometry(pre_idx));
                let post_idx = post_batches.len();
                post_batches.push(DrawBatch {
                    clip: Some(next_clip),
                    vertices: Vec::new(),
                });
                post_order.push(BatchOp::Geometry(post_idx));
                glass_batches.push(GlassBatch {
                    clip: Some(next_clip),
                    vertices: Vec::new(),
                });
            }
            DrawCommand::PopClip => {
                clip_stack.pop();
                let next = clip_stack.last().copied();
                let pre_idx = pre_batches.len();
                pre_batches.push(DrawBatch {
                    clip: next,
                    vertices: Vec::new(),
                });
                pre_order.push(BatchOp::Geometry(pre_idx));
                let post_idx = post_batches.len();
                post_batches.push(DrawBatch {
                    clip: next,
                    vertices: Vec::new(),
                });
                post_order.push(BatchOp::Geometry(post_idx));
                glass_batches.push(GlassBatch {
                    clip: next,
                    vertices: Vec::new(),
                });
            }
            DrawCommand::BackdropSurface {
                rect,
                radius,
                material,
                policy,
            } => match material.resolve_for(effect_quality, *policy) {
                BackdropMaterial::Solid { color } => {
                    push_sdf_quad(
                        &mut batches.last_mut().expect("batch").vertices,
                        *rect,
                        scale_alpha(color, opacity),
                        SdfParams {
                            radius: *radius,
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
                        &mut batches.last_mut().expect("batch").vertices,
                        *rect,
                        scale_alpha(col, 1.0),
                        SdfParams {
                            radius: *radius,
                            param1: 0.0,
                            mode: 0.0,
                        },
                        surface,
                    );
                    push_sdf_quad(
                        &mut batches.last_mut().expect("batch").vertices,
                        *rect,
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
                            radius: *radius,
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
                    seen_glass = true;
                    push_glass_quad(
                        &mut glass_batches.last_mut().expect("glass").vertices,
                        *rect,
                        [w, h],
                        scale_alpha(tint, opacity),
                        [*radius, 0.0, 0.0, rim_light],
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
                    seen_glass = true;
                    push_glass_quad(
                        &mut glass_batches.last_mut().expect("glass").vertices,
                        *rect,
                        [w, h],
                        scale_alpha(tint, opacity),
                        [*radius, refraction * dpi, dispersion * dpi, rim_light],
                        [thickness, saturation, 1.0, blur_radius * dpi],
                    );
                }
                BackdropMaterial::CustomShader { tint, .. } => {
                    push_sdf_quad(
                        &mut batches.last_mut().expect("batch").vertices,
                        *rect,
                        scale_alpha(tint, opacity),
                        SdfParams {
                            radius: *radius,
                            param1: 0.0,
                            mode: 0.0,
                        },
                        surface,
                    );
                }
            },
            DrawCommand::PushLayer {
                opacity: layer_op, ..
            } => {
                opacity_stack.push(opacity * layer_op.clamp(0.0, 1.0));
            }
            DrawCommand::PopLayer => {
                if opacity_stack.len() > 1 {
                    opacity_stack.pop();
                }
            }
            DrawCommand::StyledTextRun {
                origin,
                text,
                font_size,
                style,
                color,
            } => {
                let c = scale_alpha(*color, opacity);
                let shaped =
                    text_engine.shape_line_cached(text, map_text_style(*style), *font_size, dpi);
                let out = &mut batches.last_mut().expect("batch").vertices;
                push_shaped_line(out, &shaped, *origin, c, surface);
            }
            DrawCommand::AlignedTextRun {
                rect,
                text,
                font_size,
                style,
                align,
                color,
            } => {
                let c = scale_alpha(*color, opacity);
                let shaped =
                    text_engine.shape_line_cached(text, map_text_style(*style), *font_size, dpi);
                let origin_x = match align {
                    TextAlign::Start => rect.x,
                    TextAlign::Center => rect.x + (rect.width - shaped.width) * 0.5,
                    TextAlign::End => rect.x + rect.width - shaped.width,
                };
                let origin_y = rect.y + (rect.height - shaped.line_height) * 0.5;
                let out = &mut batches.last_mut().expect("batch").vertices;
                push_shaped_line(out, &shaped, (origin_x, origin_y), c, surface);
            }
            DrawCommand::TrackedTextRun {
                rect,
                text,
                font_size,
                style,
                align,
                letter_spacing,
                color,
            } => {
                let c = scale_alpha(*color, opacity);
                let base =
                    text_engine.shape_line_cached(text, map_text_style(*style), *font_size, dpi);
                let shaped = base.with_letter_spacing(*letter_spacing);
                let origin_x = match align {
                    TextAlign::Start => rect.x,
                    TextAlign::Center => rect.x + (rect.width - shaped.width) * 0.5,
                    TextAlign::End => rect.x + rect.width - shaped.width,
                };
                let origin_y = rect.y + (rect.height - shaped.line_height) * 0.5;
                let out = &mut batches.last_mut().expect("batch").vertices;
                push_shaped_line(out, &shaped, (origin_x, origin_y), c, surface);
            }
            DrawCommand::RichTextRun {
                origin,
                text,
                font_size,
                default_style,
                default_color,
                spans,
            } => {
                let out = &mut batches.last_mut().expect("batch").vertices;
                push_rich_text_run(
                    out,
                    RichRunParams {
                        origin: *origin,
                        text: text.as_str(),
                        font_size: *font_size,
                        default_style: *default_style,
                        default_color: *default_color,
                        spans,
                        opacity,
                    },
                    text_engine,
                    surface,
                );
            }
            DrawCommand::Icon { rect, name, color } => {
                if let Some(icon) = VectorIcon::from_name(name) {
                    let size_px = rect.width.min(rect.height).max(4.0);
                    let region = text_engine.rasterize_icon(icon, size_px, dpi);
                    if region.width > 0 && region.height > 0 {
                        let c = scale_alpha(*color, opacity);
                        let iw = region.width as f32 / dpi;
                        let ih = region.height as f32 / dpi;
                        let r = Rect::new(
                            rect.x + (rect.width - iw) * 0.5,
                            rect.y + (rect.height - ih) * 0.5,
                            iw,
                            ih,
                        );
                        push_glyph_quad(
                            &mut batches.last_mut().expect("batch").vertices,
                            r,
                            c,
                            [region.u0, region.v0, region.u1, region.v1],
                            surface,
                        );
                    }
                }
            }
            DrawCommand::Ripple {
                rect,
                radius,
                center,
                ripple_radius,
                color,
            } => {
                push_ripple_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    RippleSpec {
                        rect: *rect,
                        radius: *radius,
                        center: *center,
                        ripple_radius: *ripple_radius,
                    },
                    scale_alpha(*color, opacity),
                    surface,
                );
            }
            DrawCommand::ImageBlit { rect, texture_id } => {
                let mut vertices = Vec::with_capacity(6);
                push_image_quad(&mut vertices, *rect, w, h, 0.0, opacity);
                if !vertices.is_empty() {
                    let clip = clip_stack.last().copied();
                    let (target, order) = if seen_glass {
                        (&mut image_batches, &mut post_order)
                    } else {
                        (&mut pre_image_batches, &mut pre_order)
                    };
                    let img_idx = target.len();
                    target.push(ImageDrawBatch {
                        clip,
                        texture_id: *texture_id,
                        vertices,
                    });
                    order.push(BatchOp::Image(img_idx));
                    let next_geom_idx = batches.len();
                    batches.push(DrawBatch {
                        clip,
                        vertices: Vec::new(),
                    });
                    order.push(BatchOp::Geometry(next_geom_idx));
                }
            }
            DrawCommand::RoundedImage {
                rect,
                radius,
                texture_id,
                tint,
            } => {
                let mut vertices = Vec::with_capacity(6);
                push_image_quad(&mut vertices, *rect, w, h, *radius, tint.a * opacity);
                if !vertices.is_empty() {
                    let clip = clip_stack.last().copied();
                    let (target, order) = if seen_glass {
                        (&mut image_batches, &mut post_order)
                    } else {
                        (&mut pre_image_batches, &mut pre_order)
                    };
                    let img_idx = target.len();
                    target.push(ImageDrawBatch {
                        clip,
                        texture_id: *texture_id,
                        vertices,
                    });
                    order.push(BatchOp::Image(img_idx));
                    let next_geom_idx = batches.len();
                    batches.push(DrawBatch {
                        clip,
                        vertices: Vec::new(),
                    });
                    order.push(BatchOp::Geometry(next_geom_idx));
                }
            }
            DrawCommand::VideoSurface {
                rect,
                radius,
                surface_id,
                fit,
                opacity: vid_opacity,
            } => {
                video_cmds.push(VideoDrawCmd {
                    clip: clip_stack.last().copied(),
                    rect: *rect,
                    radius: *radius,
                    surface_id: *surface_id,
                    fit: *fit,
                    opacity: (*vid_opacity * opacity).clamp(0.0, 1.0),
                    surface_w: w,
                    surface_h: h,
                });
            }
        }
    }

    let compact = |batches: &mut Vec<DrawBatch>, order: &mut Vec<BatchOp>| {
        let mut remap = Vec::with_capacity(batches.len());
        let mut next = 0usize;
        for b in batches.iter() {
            if !b.vertices.is_empty() {
                remap.push(Some(next));
                next += 1;
            } else {
                remap.push(None);
            }
        }
        batches.retain(|b| !b.vertices.is_empty());
        order.retain_mut(|op| match op {
            BatchOp::Geometry(idx) => {
                if let Some(new_idx) = remap.get(*idx).copied().flatten() {
                    *idx = new_idx;
                    true
                } else {
                    false
                }
            }
            BatchOp::Image(_) => true,
        });
    };
    compact(&mut pre_batches, &mut pre_order);
    compact(&mut post_batches, &mut post_order);
    glass_batches.retain(|b| !b.vertices.is_empty());
    if !seen_glass {
        // No glass in this layer: merge into post_glass while preserving exact interleaved order.
        let geom_off = pre_batches.len();
        let img_off = pre_image_batches.len();
        pre_batches.extend(post_batches);
        pre_image_batches.extend(image_batches);
        pre_order.extend(post_order.into_iter().map(|op| match op {
            BatchOp::Geometry(i) => BatchOp::Geometry(i + geom_off),
            BatchOp::Image(i) => BatchOp::Image(i + img_off),
        }));
        return TessellatedLayer {
            pre_glass: Vec::new(),
            glass: Vec::new(),
            post_glass: pre_batches,
            pre_glass_images: Vec::new(),
            images: pre_image_batches,
            pre_order: Vec::new(),
            post_order: pre_order,
            videos: video_cmds,
        };
    }
    TessellatedLayer {
        pre_glass: pre_batches,
        glass: glass_batches,
        post_glass: post_batches,
        pre_glass_images: pre_image_batches,
        images: image_batches,
        pre_order,
        post_order,
        videos: video_cmds,
    }
}

#[allow(clippy::too_many_arguments)]
fn tessellate_border_sides(
    verts: &mut Vec<Vertex>,
    rect: Rect,
    edges: astra_render::BorderEdges,
    opacity: f32,
    surface: SurfaceMetrics,
) {
    let flat = SdfParams { radius: 0.0, param1: 0.0, mode: 0.0 };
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

fn tessellate_multi_linear_gradient(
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
fn tessellate_conic_gradient(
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
