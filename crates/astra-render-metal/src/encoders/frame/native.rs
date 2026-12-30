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
