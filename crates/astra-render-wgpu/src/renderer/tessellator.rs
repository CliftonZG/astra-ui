//! Converts `astra_render::DisplayList` commands into clip-batched SDF + glyph-atlas vertices.

use crate::glass::GlassBatch;
use crate::tessellator_effects::{
    tessellate_backdrop_surface, tessellate_chamfer_rect, tessellate_radial_gradient,
};
use crate::tessellator_primitives::try_tessellate_primitive;
use crate::tessellator_text::try_tessellate_text_or_icon;
use crate::backend::video_pass::VideoDrawCmd;
use crate::image_pipeline::{push_image_quad, ImageDrawBatch};
pub use crate::tessellator_geom::srgb_to_linear;
use crate::tessellator_geom::{
    push_gradient_quad, push_ripple_quad, scale_alpha, GradientSpec, RippleSpec, SurfaceMetrics,
};
use crate::tessellator_vector::push_line_segment;
use astra_render::{
    DisplayList, DrawCommand, EffectQuality, Rect,
};
use astra_text::{FontStyle, TextEngine};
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
            } => tessellate_radial_gradient(
                &mut batches.last_mut().expect("batch").vertices,
                *rect,
                *radius,
                *center,
                *gradient_radius,
                *inner_color,
                *outer_color,
                opacity,
                surface,
            ),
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
            DrawCommand::ChamferRect { rect, cut, color } => tessellate_chamfer_rect(
                &mut batches.last_mut().expect("batch").vertices,
                *rect,
                *cut,
                *color,
                opacity,
                surface,
            ),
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
            } => tessellate_backdrop_surface(
                &mut batches.last_mut().expect("batch").vertices,
                &mut glass_batches.last_mut().expect("glass").vertices,
                &mut seen_glass,
                *rect,
                *radius,
                material,
                *policy,
                effect_quality,
                opacity,
                surface,
            ),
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
            other => {
                if !try_tessellate_primitive(
                    other,
                    &mut batches.last_mut().expect("batch").vertices,
                    opacity,
                    surface,
                ) {
                    try_tessellate_text_or_icon(
                        other,
                        batches,
                        opacity,
                        surface,
                        text_engine,
                        text_style,
                    );
                }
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

