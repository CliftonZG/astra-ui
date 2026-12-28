//! Unified Metal frame encoder walking an Astra [`DisplayList`] with scissor-grouped batches.

mod primitives;
pub mod unified;
pub mod vector;

#[cfg(test)]
mod tests;

pub use unified::{
    build_unified_frame_plan, OrderedDrawBatch, UnifiedFrameConfig, UnifiedFramePlan,
};
pub use vector::{
    push_metal_circle, push_metal_cubic_bezier, push_metal_hairline, push_metal_line_segment,
};

use crate::encoders::draw::{push_metal_quad, push_metal_quad_styled};
use crate::pipelines::gradient::MetalGradientVertex;
use crate::pipelines::image::MetalImageVertex;
use crate::pipelines::quad::MetalQuadInstance;
use crate::scissor::ClipStack;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};

/// Converts a single sRGB channel (`0.0..=1.0`) to linear space for `*sRGB` Metal drawables.
#[inline]
#[must_use]
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Applies a layer `opacity` multiplier in perceptual sRGB space for `BGRA8Unorm` drawables
/// (matching SwiftUI/CoreGraphics/AppKit alpha compositing 1:1).
#[inline]
#[must_use]
pub fn color_to_linear(color: ColorRgba, opacity: f32) -> ColorRgba {
    ColorRgba {
        r: color.r.clamp(0.0, 1.0),
        g: color.g.clamp(0.0, 1.0),
        b: color.b.clamp(0.0, 1.0),
        a: (color.a * opacity).clamp(0.0, 1.0),
    }
}

/// Batched quad draw slice paired with an active clip stack state.
#[derive(Debug, Clone)]
pub struct ScissoredQuadBatch {
    pub vertices: Vec<MetalQuadInstance>,
    pub scissor: crate::scissor::ScissorBounds,
}

/// Splits `list` into scissor-grouped quad batches honoring `PushClip` / `PopClip` and `PushLayer` opacity.
///
/// Completely clipped commands (empty scissor intersection) are culled before GPU upload.
#[must_use]
pub fn build_scissored_quad_batches(
    list: &DisplayList,
    viewport: (f32, f32),
    scale_factor: f32,
    drawable_size: (u64, u64),
) -> Vec<ScissoredQuadBatch> {
    let mut clips = ClipStack::new();
    let mut opacity_stack = vec![1.0_f32];
    let mut batches: Vec<ScissoredQuadBatch> = Vec::new();
    let mut current: Vec<MetalQuadInstance> = Vec::new();

    let flush = |clips: &ClipStack,
                 current: &mut Vec<MetalQuadInstance>,
                 batches: &mut Vec<ScissoredQuadBatch>| {
        if current.is_empty() {
            return;
        }
        if let Some(scissor) = clips.active_scissor(scale_factor, drawable_size.0, drawable_size.1)
        {
            batches.push(ScissoredQuadBatch {
                vertices: std::mem::take(current),
                scissor,
            });
        } else {
            current.clear();
        }
    };

    for cmd in &list.commands {
        let opacity = *opacity_stack.last().unwrap_or(&1.0);
        match *cmd {
            DrawCommand::PushLayer {
                opacity: layer_op, ..
            } => {
                opacity_stack.push((opacity * layer_op).clamp(0.0, 1.0));
            }
            DrawCommand::PopLayer => {
                if opacity_stack.len() > 1 {
                    opacity_stack.pop();
                }
            }
            DrawCommand::PushClip { rect } => {
                flush(&clips, &mut current, &mut batches);
                clips.push(rect);
            }
            DrawCommand::PopClip => {
                flush(&clips, &mut current, &mut batches);
                clips.pop();
            }
            DrawCommand::FillRect { rect, color } => {
                if clips
                    .active_scissor(scale_factor, drawable_size.0, drawable_size.1)
                    .is_some()
                {
                    push_metal_quad(
                        &mut current,
                        rect,
                        viewport,
                        color_to_linear(color, opacity),
                        0.0,
                    );
                }
            }
            DrawCommand::RoundedRect { rect, radius, color } => {
                if clips.active_scissor(scale_factor, drawable_size.0, drawable_size.1).is_some() {
                    push_metal_quad(&mut current, rect, viewport, color_to_linear(color, opacity), radius);
                }
            }
            DrawCommand::RoundedBorder { rect, radius, width, color } => {
                if clips.active_scissor(scale_factor, drawable_size.0, drawable_size.1).is_some() {
                    push_metal_quad_styled(&mut current, rect, viewport, color_to_linear(color, opacity), radius, width.max(0.5));
                }
            }
            DrawCommand::StrokeRect { rect, width, color } => {
                if clips
                    .active_scissor(scale_factor, drawable_size.0, drawable_size.1)
                    .is_some()
                {
                    let w = width.max(0.5);
                    let c = color_to_linear(color, opacity);
                    push_metal_quad(
                        &mut current,
                        Rect::new(rect.x, rect.y, rect.width, w),
                        viewport,
                        c,
                        0.0,
                    );
                    push_metal_quad(
                        &mut current,
                        Rect::new(rect.x, rect.y + rect.height - w, rect.width, w),
                        viewport,
                        c,
                        0.0,
                    );
                    push_metal_quad(
                        &mut current,
                        Rect::new(rect.x, rect.y, w, rect.height),
                        viewport,
                        c,
                        0.0,
                    );
                    push_metal_quad(
                        &mut current,
                        Rect::new(rect.x + rect.width - w, rect.y, w, rect.height),
                        viewport,
                        c,
                        0.0,
                    );
                }
            }
            DrawCommand::Shadow { rect, radius, blur, color } => {
                if clips.active_scissor(scale_factor, drawable_size.0, drawable_size.1).is_some() {
                    crate::encoders::draw::push_metal_quad_shadow(
                        &mut current,
                        rect,
                        viewport,
                        color_to_linear(color, opacity),
                        radius,
                        blur,
                    );
                }
            }
            DrawCommand::Hairline { x0, y0, x1, y1, color }
                if clips.active_scissor(scale_factor, drawable_size.0, drawable_size.1).is_some() =>
            {
                push_metal_hairline(&mut current, (x0, y0), (x1, y1), viewport, scale_factor, color_to_linear(color, opacity));
            }
            _ => {}
        }
    }
    flush(&clips, &mut current, &mut batches);
    batches
}

/// Batched rounded linear-gradient draw slice paired with an active scissor state.
#[derive(Debug, Clone)]
pub struct ScissoredGradientBatch {
    pub vertices: Vec<MetalGradientVertex>,
    pub scissor: crate::scissor::ScissorBounds,
}

/// Batched rounded/image blit draw slice referencing a texture ID and active scissor state.
#[derive(Debug, Clone)]
pub struct ScissoredImageBatch {
    pub texture_id: u64,
    pub vertices: Vec<MetalImageVertex>,
    pub scissor: crate::scissor::ScissorBounds,
}

/// Splits `list` into scissor-grouped `LinearGradient` batches honoring clips and layer opacity.
#[must_use]
pub fn build_scissored_gradient_batches(
    list: &DisplayList,
    viewport: (f32, f32),
    scale_factor: f32,
    drawable_size: (u64, u64),
) -> Vec<ScissoredGradientBatch> {
    let mut clips = ClipStack::new();
    let mut opacity_stack = vec![1.0_f32];
    let mut batches: Vec<ScissoredGradientBatch> = Vec::new();
    let mut current: Vec<MetalGradientVertex> = Vec::new();

    let flush = |clips: &ClipStack,
                 current: &mut Vec<MetalGradientVertex>,
                 batches: &mut Vec<ScissoredGradientBatch>| {
        if current.is_empty() {
            return;
        }
        if let Some(scissor) = clips.active_scissor(scale_factor, drawable_size.0, drawable_size.1)
        {
            batches.push(ScissoredGradientBatch {
                vertices: std::mem::take(current),
                scissor,
            });
        } else {
            current.clear();
        }
    };

    for cmd in &list.commands {
        let opacity = *opacity_stack.last().unwrap_or(&1.0);
        match *cmd {
            DrawCommand::PushLayer { opacity: op, .. } => {
                opacity_stack.push((opacity * op).clamp(0.0, 1.0))
            }
            DrawCommand::PopLayer => {
                if opacity_stack.len() > 1 {
                    opacity_stack.pop();
                }
            }
            DrawCommand::PushClip { rect } => {
                flush(&clips, &mut current, &mut batches);
                clips.push(rect);
            }
            DrawCommand::PopClip => {
                flush(&clips, &mut current, &mut batches);
                clips.pop();
            }
            DrawCommand::LinearGradient {
                rect,
                radius,
                angle_deg,
                start_color,
                end_color,
            } => {
                if clips
                    .active_scissor(scale_factor, drawable_size.0, drawable_size.1)
                    .is_none()
                {
                    continue;
                }
                primitives::encode_gradient(
                    &mut current,
                    rect,
                    radius,
                    angle_deg,
                    color_to_linear(start_color, opacity),
                    color_to_linear(end_color, opacity),
                    viewport,
                );
            }
            DrawCommand::RadialGradient {
                rect,
                radius,
                gradient_radius,
                inner_color,
                outer_color,
                ..
            } => {
                if clips
                    .active_scissor(scale_factor, drawable_size.0, drawable_size.1)
                    .is_none()
                {
                    continue;
                }
                primitives::encode_radial_gradient(
                    &mut current,
                    rect,
                    radius,
                    gradient_radius,
                    color_to_linear(inner_color, opacity),
                    color_to_linear(outer_color, opacity),
                    viewport,
                );
            }
            _ => {}
        }
    }
    flush(&clips, &mut current, &mut batches);
    batches
}

/// Splits `list` into scissor-grouped `ImageBlit` and `RoundedImage` batches.
#[must_use]
pub fn build_scissored_image_batches(
    list: &DisplayList,
    viewport: (f32, f32),
    scale_factor: f32,
    drawable_size: (u64, u64),
) -> Vec<ScissoredImageBatch> {
    let mut clips = ClipStack::new();
    let mut opacity_stack = vec![1.0_f32];
    let mut batches: Vec<ScissoredImageBatch> = Vec::new();
    let white = ColorRgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };

    for cmd in &list.commands {
        let opacity = *opacity_stack.last().unwrap_or(&1.0);
        let (rect, radius, texture_id, tint) = match *cmd {
            DrawCommand::PushLayer { opacity: op, .. } => {
                opacity_stack.push((opacity * op).clamp(0.0, 1.0));
                continue;
            }
            DrawCommand::PopLayer => {
                if opacity_stack.len() > 1 {
                    opacity_stack.pop();
                }
                continue;
            }
            DrawCommand::PushClip { rect } => {
                clips.push(rect);
                continue;
            }
            DrawCommand::PopClip => {
                clips.pop();
                continue;
            }
            DrawCommand::ImageBlit { rect, texture_id } => (rect, 0.0, texture_id, white),
            DrawCommand::RoundedImage {
                rect,
                radius,
                texture_id,
                tint,
            } => (rect, radius, texture_id, tint),
            _ => continue,
        };
        let Some(scissor) = clips.active_scissor(scale_factor, drawable_size.0, drawable_size.1)
        else {
            continue;
        };
        let mut vertices = Vec::with_capacity(6);
        primitives::encode_image(&mut vertices, rect, radius, color_to_linear(tint, opacity), viewport);
        batches.push(ScissoredImageBatch { texture_id, scissor, vertices });
    }
    batches
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use super::unified::{build_unified_frame_plan, OrderedDrawBatch, UnifiedFrameConfig};
    use super::{
        build_scissored_gradient_batches, build_scissored_image_batches,
        build_scissored_quad_batches,
    };
    use crate::encoders::draw::native::{encode_quad_draw, encode_quad_draw_ring, MetalBufferRing};
    use crate::encoders::text::native::{encode_text_draw_ring, upload_atlas_r8};
    use crate::pipelines::gradient::native::GradientPipeline;
    use crate::pipelines::image::native::ImagePipeline;
    use crate::pipelines::quad::native::QuadPipeline;
    use crate::pipelines::ripple::native::RipplePipeline;
    use crate::pipelines::text::native::TextPipeline;
    use crate::scissor::apply_scissor;
    use crate::video::native::{MetalVideoPipeline, MetalVideoTexturePool};
    use crate::video::{build_metal_video_instance, MetalVideoFit};
    use astra_render::{DisplayList, VideoFit};
    use astra_text::TextEngine;
    use metal::{Device, MTLPrimitiveType, RenderCommandEncoderRef, Texture};
    use std::collections::HashMap;

    /// Per-frame parameters for [`encode_display_list_quads_ring`].
    pub struct QuadFrameParams<'a> {
        pub list: &'a DisplayList,
        pub viewport: (f32, f32),
        pub scale_factor: f32,
        pub drawable_size: (u64, u64),
    }

    /// Bundled Metal render pipelines used by [`encode_display_list_unified_ring`].
    pub struct UnifiedPipelines<'a> {
        pub quad: &'a QuadPipeline,
        pub gradient: &'a GradientPipeline,
        pub image: &'a ImagePipeline,
        pub text: &'a TextPipeline,
        pub ripple: &'a RipplePipeline,
        pub video: Option<(&'a MetalVideoPipeline, &'a MetalVideoTexturePool)>,
    }

    /// Per-frame inputs for [`encode_display_list_unified_ring`].
    pub struct UnifiedFrameParams<'a> {
        pub list: &'a DisplayList,
        pub text_engine: &'a mut TextEngine,
        pub config: &'a UnifiedFrameConfig,
    }

    /// Encodes the entire [`DisplayList`] in strict painter order using a single pass over
    /// [`UnifiedPipelines`] and [`MetalBufferRing`], syncing the glyph atlas if dirty.
    pub fn encode_display_list_unified_ring(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipelines: &UnifiedPipelines<'_>,
        atlas_tex: &Texture,
        textures: &HashMap<u64, Texture>,
        ring: &mut MetalBufferRing,
        frame: UnifiedFrameParams<'_>,
    ) -> usize {
        let UnifiedFrameParams { list, text_engine, config } = frame;
        let plan = build_unified_frame_plan(list, text_engine, config);
        if text_engine.atlas().is_dirty() {
            let atlas = text_engine.atlas();
            upload_atlas_r8(atlas_tex, u64::from(atlas.width()), u64::from(atlas.height()), atlas.pixels());
            text_engine.atlas_mut().clear_dirty();
        }
        let mut draws = 0;
        for batch in plan.batches {
            match batch {
                OrderedDrawBatch::Quads { scissor, vertices } if !vertices.is_empty() => {
                    apply_scissor(encoder, scissor);
                    encode_quad_draw_ring(device, encoder, pipelines.quad, ring, &vertices);
                    draws += 1;
                }
                OrderedDrawBatch::Gradients { scissor, vertices } if !vertices.is_empty() => {
                    apply_scissor(encoder, scissor);
                    let (buffer, offset) = ring.upload(device, &vertices);
                    encoder.set_render_pipeline_state(&pipelines.gradient.state);
                    encoder.set_vertex_buffer(0, Some(buffer), offset);
                    encoder.draw_primitives_instanced(
                        MTLPrimitiveType::TriangleStrip,
                        0,
                        4,
                        vertices.len() as u64,
                    );
                    draws += 1;
                }
                OrderedDrawBatch::Image { scissor, texture_id, vertices } if !vertices.is_empty() => {
                    let Some(tex) = textures.get(&texture_id) else {
                        continue;
                    };
                    apply_scissor(encoder, scissor);
                    let (buffer, offset) = ring.upload(device, &vertices);
                    encoder.set_render_pipeline_state(&pipelines.image.state);
                    encoder.set_vertex_buffer(0, Some(buffer), offset);
                    encoder.set_fragment_texture(0, Some(tex));
                    encoder.set_fragment_sampler_state(0, Some(&pipelines.image.sampler));
                    encoder.draw_primitives_instanced(
                        MTLPrimitiveType::TriangleStrip,
                        0,
                        4,
                        vertices.len() as u64,
                    );
                    draws += 1;
                }
                OrderedDrawBatch::Text { scissor, vertices } if !vertices.is_empty() => {
                    apply_scissor(encoder, scissor);
                    encode_text_draw_ring(device, encoder, pipelines.text, atlas_tex, ring, &vertices);
                    draws += 1;
                }
                OrderedDrawBatch::Ripples { scissor, vertices } if !vertices.is_empty() => {
                    apply_scissor(encoder, scissor);
                    let (buffer, offset) = ring.upload(device, &vertices);
                    encoder.set_render_pipeline_state(&pipelines.ripple.state);
                    encoder.set_vertex_buffer(0, Some(buffer), offset);
                    encoder.draw_primitives_instanced(
                        MTLPrimitiveType::TriangleStrip,
                        0,
                        4,
                        vertices.len() as u64,
                    );
                    draws += 1;
                }
                OrderedDrawBatch::Video {
                    scissor,
                    surface_id,
                    rect,
                    radius,
                    fit,
                    opacity,
                    viewport,
                } => {
                    let Some((video_pipe, video_pool)) = pipelines.video else {
                        continue;
                    };
                    let Some(surface) = video_pool.get(surface_id) else {
                        continue;
                    };
                    let m_fit = match fit {
                        VideoFit::Contain => MetalVideoFit::Contain,
                        VideoFit::Cover => MetalVideoFit::Cover,
                        VideoFit::Fill => MetalVideoFit::Fill,
                    };
                    if let Some(inst) = build_metal_video_instance(
                        rect,
                        viewport.0,
                        viewport.1,
                        surface.width,
                        surface.height,
                        radius,
                        m_fit,
                        opacity,
                        surface.color_space,
                        surface.color_range,
                    ) {
                        apply_scissor(encoder, scissor);
                        video_pipe.encode_draw(encoder, surface, &inst);
                        draws += 1;
                    }
                }
                _ => {}
            }
        }
        draws
    }

    /// Encodes all scissor-grouped quad commands from `frame.list` using a reusable [`crate::MetalBufferRing`].
    pub fn encode_display_list_quads_ring(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &QuadPipeline,
        ring: &mut MetalBufferRing,
        frame: QuadFrameParams<'_>,
    ) -> usize {
        let batches = build_scissored_quad_batches(frame.list, frame.viewport, frame.scale_factor, frame.drawable_size);
        let count = batches.len();
        for batch in batches {
            apply_scissor(encoder, batch.scissor);
            encode_quad_draw_ring(device, encoder, pipeline, ring, &batch.vertices);
        }
        count
    }

    /// Encodes all scissor-grouped `LinearGradient` commands using `ring`.
    pub fn encode_display_list_gradients_ring(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &GradientPipeline,
        ring: &mut MetalBufferRing,
        frame: QuadFrameParams<'_>,
    ) -> usize {
        let batches = build_scissored_gradient_batches(frame.list, frame.viewport, frame.scale_factor, frame.drawable_size);
        let count = batches.len();
        for batch in batches {
            apply_scissor(encoder, batch.scissor);
            let (buffer, offset) = ring.upload(device, &batch.vertices);
            encoder.set_render_pipeline_state(&pipeline.state);
            encoder.set_vertex_buffer(0, Some(buffer), offset);
            encoder.draw_primitives_instanced(
                MTLPrimitiveType::TriangleStrip,
                0,
                4,
                batch.vertices.len() as u64,
            );
        }
        count
    }

    /// Encodes all scissor-grouped `ImageBlit` / `RoundedImage` commands found in `textures`.
    pub fn encode_display_list_images_ring(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &ImagePipeline,
        textures: &HashMap<u64, Texture>,
        ring: &mut MetalBufferRing,
        frame: QuadFrameParams<'_>,
    ) -> usize {
        let batches = build_scissored_image_batches(frame.list, frame.viewport, frame.scale_factor, frame.drawable_size);
        let mut drawn = 0;
        for batch in batches {
            let Some(tex) = textures.get(&batch.texture_id) else {
                continue;
            };
            apply_scissor(encoder, batch.scissor);
            let (buffer, offset) = ring.upload(device, &batch.vertices);
            encoder.set_render_pipeline_state(&pipeline.state);
            encoder.set_vertex_buffer(0, Some(buffer), offset);
            encoder.set_fragment_texture(0, Some(tex));
            encoder.set_fragment_sampler_state(0, Some(&pipeline.sampler));
            encoder.draw_primitives_instanced(
                MTLPrimitiveType::TriangleStrip,
                0,
                4,
                batch.vertices.len() as u64,
            );
            drawn += 1;
        }
        drawn
    }

    /// Encodes all scissor-grouped quad commands from `list` directly into a Metal encoder.
    pub fn encode_display_list_quads(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &QuadPipeline,
        list: &DisplayList,
        viewport: (f32, f32),
        scale_factor: f32,
        drawable_size: (u64, u64),
    ) -> usize {
        let batches = build_scissored_quad_batches(list, viewport, scale_factor, drawable_size);
        let count = batches.len();
        for batch in batches {
            apply_scissor(encoder, batch.scissor);
            encode_quad_draw(device, encoder, pipeline, &batch.vertices);
        }
        count
    }
}
