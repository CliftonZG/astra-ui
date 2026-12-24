//! Unified Metal frame encoder walking an Astra [`DisplayList`] with scissor-grouped batches.

use crate::draw::{push_metal_quad, push_metal_quad_styled};
use crate::pipeline::MetalQuadVertex;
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

    let flush = |clips: &ClipStack, current: &mut Vec<MetalQuadVertex>, batches: &mut Vec<ScissoredQuadBatch>| {
        if current.is_empty() {
            return;
        }
        if let Some(scissor) = clips.active_scissor(scale_factor, drawable_size.0, drawable_size.1) {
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
            DrawCommand::PushLayer { opacity: layer_op, .. } => {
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
                if clips.active_scissor(scale_factor, drawable_size.0, drawable_size.1).is_some() {
                    push_metal_quad(&mut current, rect, viewport, color_to_linear(color, opacity), 0.0);
                }
            }
            DrawCommand::RoundedRect {
                rect,
                radius,
                color,
            } => {
                if clips.active_scissor(scale_factor, drawable_size.0, drawable_size.1).is_some() {
                    push_metal_quad(&mut current, rect, viewport, color_to_linear(color, opacity), radius);
                }
            }
            DrawCommand::RoundedBorder {
                rect,
                radius,
                width,
                color,
            } => {
                if clips.active_scissor(scale_factor, drawable_size.0, drawable_size.1).is_some() {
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
                if clips.active_scissor(scale_factor, drawable_size.0, drawable_size.1).is_some() {
                    let w = width.max(0.5);
                    let c = color_to_linear(color, opacity);
                    push_metal_quad(&mut current, Rect::new(rect.x, rect.y, rect.width, w), viewport, c, 0.0);
                    push_metal_quad(&mut current, Rect::new(rect.x, rect.y + rect.height - w, rect.width, w), viewport, c, 0.0);
                    push_metal_quad(&mut current, Rect::new(rect.x, rect.y, w, rect.height), viewport, c, 0.0);
                    push_metal_quad(&mut current, Rect::new(rect.x + rect.width - w, rect.y, w, rect.height), viewport, c, 0.0);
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
                push_metal_quad(&mut current, Rect::new(x, y, w, h), viewport, color_to_linear(color, opacity), 0.0);
            }
            _ => {}
        }
    }
    flush(&clips, &mut current, &mut batches);
    batches
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use super::build_scissored_quad_batches;
    use crate::draw::native::encode_quad_draw;
    use crate::pipeline::native::QuadPipeline;
    use crate::scissor::apply_scissor;
    use astra_render::DisplayList;
    use metal::{Device, RenderCommandEncoderRef};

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
        ring: &mut crate::draw::native::MetalBufferRing,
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
            crate::draw::native::encode_quad_draw_ring(
                device,
                encoder,
                pipeline,
                ring,
                &batch.vertices,
            );
        }
        count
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
}
