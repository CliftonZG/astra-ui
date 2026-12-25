//! Unified Metal frame encoder walking an Astra [`DisplayList`] with scissor-grouped batches.

use crate::encoders::draw::{push_metal_quad, push_metal_quad_styled};
use crate::pipelines::gradient::MetalGradientVertex;
use crate::pipelines::image::MetalImageVertex;
use crate::pipelines::quad::MetalQuadVertex;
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

/// Converts an sRGB [`ColorRgba`] with a layer `opacity` multiplier into linear space.
#[inline]
#[must_use]
pub fn color_to_linear(color: ColorRgba, opacity: f32) -> ColorRgba {
    ColorRgba {
        r: srgb_to_linear(color.r),
        g: srgb_to_linear(color.g),
        b: srgb_to_linear(color.b),
        a: (color.a * opacity).clamp(0.0, 1.0),
    }
}

/// Batched quad draw slice paired with an active clip stack state.
#[derive(Debug, Clone)]
pub struct ScissoredQuadBatch {
    pub vertices: Vec<MetalQuadVertex>,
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
    let mut current: Vec<MetalQuadVertex> = Vec::new();

    let flush = |clips: &ClipStack,
                 current: &mut Vec<MetalQuadVertex>,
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
            DrawCommand::RoundedRect {
                rect,
                radius,
                color,
            } => {
                if clips
                    .active_scissor(scale_factor, drawable_size.0, drawable_size.1)
                    .is_some()
                {
                    push_metal_quad(
                        &mut current,
                        rect,
                        viewport,
                        color_to_linear(color, opacity),
                        radius,
                    );
                }
            }
            DrawCommand::RoundedBorder {
                rect,
                radius,
                width,
                color,
            } => {
                if clips
                    .active_scissor(scale_factor, drawable_size.0, drawable_size.1)
                    .is_some()
                {
                    push_metal_quad_styled(
                        &mut current,
                        rect,
                        viewport,
                        color_to_linear(color, opacity),
                        radius,
                        width.max(0.5),
                    );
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
            DrawCommand::Shadow {
                rect,
                radius,
                blur,
                color,
            } => {
                if clips
                    .active_scissor(scale_factor, drawable_size.0, drawable_size.1)
                    .is_some()
                {
                    let b = blur.max(1.0);
                    let steps = [(1.0_f32, 0.25_f32), (0.65, 0.35), (0.3, 0.45)];
                    for (spread, weight) in steps {
                        let pad = b * spread;
                        let r = Rect::new(
                            rect.x - pad,
                            rect.y - pad,
                            rect.width + pad * 2.0,
                            rect.height + pad * 2.0,
                        );
                        let c = color_to_linear(color, opacity * weight);
                        push_metal_quad(&mut current, r, viewport, c, radius + pad);
                    }
                }
            }
            DrawCommand::Hairline {
                x0,
                y0,
                x1,
                y1,
                color,
            } if clips
                .active_scissor(scale_factor, drawable_size.0, drawable_size.1)
                .is_some() =>
            {
                let x = x0.min(x1);
                let y = y0.min(y1);
                let w = (x1 - x0).abs().max(1.0);
                let h = (y1 - y0).abs().max(1.0);
                push_metal_quad(
                    &mut current,
                    Rect::new(x, y, w, h),
                    viewport,
                    color_to_linear(color, opacity),
                    0.0,
                );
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
    let vw = viewport.0.max(1.0);
    let vh = viewport.1.max(1.0);
    let to_ndc = |x: f32, y: f32| [(x / vw) * 2.0 - 1.0, 1.0 - (y / vh) * 2.0];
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
                let s = color_to_linear(start_color, opacity);
                let e = color_to_linear(end_color, opacity);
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
                let tl = to_ndc(rect.x, rect.y);
                let tr = to_ndc(rect.x + rect.width, rect.y);
                let bl = to_ndc(rect.x, rect.y + rect.height);
                let br = to_ndc(rect.x + rect.width, rect.y + rect.height);
                current.extend_from_slice(&[
                    mk(tl, [0.0, 0.0]),
                    mk(tr, [1.0, 0.0]),
                    mk(bl, [0.0, 1.0]),
                    mk(tr, [1.0, 0.0]),
                    mk(br, [1.0, 1.0]),
                    mk(bl, [0.0, 1.0]),
                ]);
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
    let vw = viewport.0.max(1.0);
    let vh = viewport.1.max(1.0);
    let to_ndc = |x: f32, y: f32| [(x / vw) * 2.0 - 1.0, 1.0 - (y / vh) * 2.0];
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
        let c = color_to_linear(tint, opacity);
        let hs = [rect.width * 0.5, rect.height * 0.5];
        let mk = |pos, uv| MetalImageVertex {
            pos,
            uv,
            local_uv: uv,
            tint: [c.r, c.g, c.b, c.a],
            half_size: hs,
            radius,
        };
        let tl = to_ndc(rect.x, rect.y);
        let tr = to_ndc(rect.x + rect.width, rect.y);
        let bl = to_ndc(rect.x, rect.y + rect.height);
        let br = to_ndc(rect.x + rect.width, rect.y + rect.height);
        batches.push(ScissoredImageBatch {
            texture_id,
            scissor,
            vertices: vec![
                mk(tl, [0.0, 0.0]),
                mk(tr, [1.0, 0.0]),
                mk(bl, [0.0, 1.0]),
                mk(tr, [1.0, 0.0]),
                mk(br, [1.0, 1.0]),
                mk(bl, [0.0, 1.0]),
            ],
        });
    }
    batches
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use super::{
        build_scissored_gradient_batches, build_scissored_image_batches,
        build_scissored_quad_batches,
    };
    use crate::encoders::draw::native::encode_quad_draw;
    use crate::pipelines::gradient::native::GradientPipeline;
    use crate::pipelines::image::native::ImagePipeline;
    use crate::pipelines::quad::native::QuadPipeline;
    use crate::scissor::apply_scissor;
    use astra_render::DisplayList;
    use metal::{Device, MTLPrimitiveType, RenderCommandEncoderRef, Texture};
    use std::collections::HashMap;

    /// Per-frame parameters for [`encode_display_list_quads_ring`].
    pub struct QuadFrameParams<'a> {
        pub list: &'a DisplayList,
        pub viewport: (f32, f32),
        pub scale_factor: f32,
        pub drawable_size: (u64, u64),
    }

    /// Encodes all scissor-grouped quad commands from `frame.list` using a reusable [`MetalBufferRing`].
    pub fn encode_display_list_quads_ring(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &QuadPipeline,
        ring: &mut crate::encoders::draw::native::MetalBufferRing,
        frame: QuadFrameParams<'_>,
    ) -> usize {
        let batches = build_scissored_quad_batches(
            frame.list,
            frame.viewport,
            frame.scale_factor,
            frame.drawable_size,
        );
        let count = batches.len();
        for batch in batches {
            apply_scissor(encoder, batch.scissor);
            crate::encoders::draw::native::encode_quad_draw_ring(
                device,
                encoder,
                pipeline,
                ring,
                &batch.vertices,
            );
        }
        count
    }

    /// Encodes all scissor-grouped `LinearGradient` commands using `ring`.
    pub fn encode_display_list_gradients_ring(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &GradientPipeline,
        ring: &mut crate::encoders::draw::native::MetalBufferRing,
        frame: QuadFrameParams<'_>,
    ) -> usize {
        let batches = build_scissored_gradient_batches(
            frame.list,
            frame.viewport,
            frame.scale_factor,
            frame.drawable_size,
        );
        let count = batches.len();
        for batch in batches {
            apply_scissor(encoder, batch.scissor);
            let (buffer, offset) = ring.upload(device, &batch.vertices);
            encoder.set_render_pipeline_state(&pipeline.state);
            encoder.set_vertex_buffer(0, Some(buffer), offset);
            encoder.draw_primitives(MTLPrimitiveType::Triangle, 0, batch.vertices.len() as u64);
        }
        count
    }

    /// Encodes all scissor-grouped `ImageBlit` / `RoundedImage` commands found in `textures`.
    pub fn encode_display_list_images_ring(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &ImagePipeline,
        textures: &HashMap<u64, Texture>,
        ring: &mut crate::encoders::draw::native::MetalBufferRing,
        frame: QuadFrameParams<'_>,
    ) -> usize {
        let batches = build_scissored_image_batches(
            frame.list,
            frame.viewport,
            frame.scale_factor,
            frame.drawable_size,
        );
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
            encoder.draw_primitives(MTLPrimitiveType::Triangle, 0, batch.vertices.len() as u64);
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

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::ColorRgba;

    #[test]
    fn frame_encoder_splits_batches_on_clips_and_culls_offscreen() {
        let c = ColorRgba {
            r: 0.2,
            g: 0.5,
            b: 0.9,
            a: 1.0,
        };
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(0.0, 0.0, 100.0, 40.0),
            color: c,
        });
        dl.push(DrawCommand::PushClip {
            rect: Rect::new(10.0, 10.0, 50.0, 50.0),
        });
        dl.push(DrawCommand::RoundedRect {
            rect: Rect::new(12.0, 12.0, 20.0, 20.0),
            radius: 4.0,
            color: c,
        });
        dl.push(DrawCommand::PushClip {
            rect: Rect::new(900.0, 900.0, 10.0, 10.0),
        });
        // Completely culled — must not emit a batch.
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(900.0, 900.0, 5.0, 5.0),
            color: c,
        });
        dl.push(DrawCommand::PopClip);
        dl.push(DrawCommand::PopClip);

        let batches = build_scissored_quad_batches(&dl, (400.0, 300.0), 2.0, (800, 600));
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].scissor.width, 800);
        assert_eq!(batches[1].scissor.x, 20);
        assert_eq!(batches[1].scissor.width, 100);
    }

    #[test]
    fn frame_encoder_batches_shadow_gradient_and_rounded_image() {
        let c = ColorRgba {
            r: 0.2,
            g: 0.5,
            b: 0.9,
            a: 1.0,
        };
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::Shadow {
            rect: Rect::new(20.0, 20.0, 80.0, 40.0),
            radius: 6.0,
            blur: 8.0,
            color: c,
        });
        dl.push(DrawCommand::LinearGradient {
            rect: Rect::new(10.0, 10.0, 100.0, 40.0),
            radius: 8.0,
            angle_deg: 90.0,
            start_color: c,
            end_color: ColorRgba {
                r: 0.9,
                g: 0.3,
                b: 0.4,
                a: 1.0,
            },
        });
        dl.push(DrawCommand::RoundedImage {
            rect: Rect::new(0.0, 0.0, 64.0, 64.0),
            radius: 12.0,
            texture_id: 7,
            tint: ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        });
        let q = build_scissored_quad_batches(&dl, (200.0, 200.0), 1.0, (200, 200));
        assert_eq!(q[0].vertices.len(), 18); // 3 soft shadow passes * 6 verts
        let g = build_scissored_gradient_batches(&dl, (200.0, 200.0), 1.0, (200, 200));
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].vertices.len(), 6);
        let im = build_scissored_image_batches(&dl, (200.0, 200.0), 1.0, (200, 200));
        assert_eq!(im.len(), 1);
        assert_eq!(im[0].texture_id, 7);
    }
}
