//! Direct Metal glyph-atlas upload and text draw encoding.

use crate::encoders::frame::color_to_linear;
use crate::pipelines::text::MetalTextVertex;
use crate::scissor::{ClipStack, ScissorBounds};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_text::{FontStyle, TextEngine, VectorIcon};

/// Batched text/icon vertex slice paired with an active scissor state.
#[derive(Debug, Clone)]
pub struct ScissoredTextBatch {
    pub vertices: Vec<MetalTextVertex>,
    pub scissor: ScissorBounds,
}

pub(crate) fn map_text_style(style: TextWeightStyle) -> FontStyle {
    match style {
        TextWeightStyle::Sans => FontStyle::Sans,
        TextWeightStyle::SansMedium => FontStyle::SansMedium,
        TextWeightStyle::SansSemiBold => FontStyle::SansSemiBold,
        TextWeightStyle::SansBold => FontStyle::SansBold,
        TextWeightStyle::Mono => FontStyle::Mono,
        TextWeightStyle::MonoBold => FontStyle::MonoBold,
        TextWeightStyle::MonoItalic => FontStyle::MonoItalic,
        TextWeightStyle::Display => FontStyle::Display,
    }
}

/// Appends 1 instanced glyph descriptor in clip-space NDC.
pub fn push_metal_glyph_quad(
    out: &mut Vec<MetalTextVertex>,
    rect: Rect,
    uv: (f32, f32, f32, f32),
    viewport: (f32, f32),
    color: ColorRgba,
) {
    push_metal_glyph_quad_rotated(out, rect, uv, viewport, color, [0.0; 4]);
}

/// Appends 1 instanced glyph descriptor with optional shader rotation
/// `[theta_rad, pivot_x_ndc, pivot_y_ndc, aspect_w_over_h]`.
pub fn push_metal_glyph_quad_rotated(
    out: &mut Vec<MetalTextVertex>,
    rect: Rect,
    uv: (f32, f32, f32, f32),
    viewport: (f32, f32),
    color: ColorRgba,
    rot_xform: [f32; 4],
) {
    let vw = viewport.0.max(1.0);
    let vh = viewport.1.max(1.0);
    let x0 = (rect.x / vw) * 2.0 - 1.0;
    let y0 = 1.0 - (rect.y / vh) * 2.0;
    let x1 = ((rect.x + rect.width) / vw) * 2.0 - 1.0;
    let y1 = 1.0 - ((rect.y + rect.height) / vh) * 2.0;

    out.push(MetalTextVertex {
        rect_ndc: [x0, y0, x1, y1],
        uv_rect: [uv.0, uv.1, uv.2, uv.3],
        color: [color.r, color.g, color.b, color.a],
        rot_xform,
    });
}

/// Shapes and batches all `TextRun`, `StyledTextRun`, `AlignedTextRun`, and `Icon` commands in `list`.
///
/// Automatically retries once if the glyph atlas recycles (`atlas_epoch` advances) mid-frame.
pub fn build_scissored_text_batches(
    list: &DisplayList,
    text_engine: &mut TextEngine,
    default_style: FontStyle,
    viewport: (f32, f32),
    scale_factor: f32,
    drawable_size: (u64, u64),
) -> Vec<ScissoredTextBatch> {
    let epoch = text_engine.atlas_epoch();
    let batches = build_scissored_text_batches_once(
        list,
        text_engine,
        default_style,
        viewport,
        scale_factor,
        drawable_size,
    );
    if text_engine.atlas_epoch() != epoch {
        return build_scissored_text_batches_once(
            list,
            text_engine,
            default_style,
            viewport,
            scale_factor,
            drawable_size,
        );
    }
    batches
}

fn build_scissored_text_batches_once(
    list: &DisplayList,
    text_engine: &mut TextEngine,
    default_style: FontStyle,
    viewport: (f32, f32),
    scale_factor: f32,
    drawable_size: (u64, u64),
) -> Vec<ScissoredTextBatch> {
    let dpi = scale_factor.max(1.0);
    let mut clips = ClipStack::new();
    let mut opacity_stack = vec![1.0_f32];
    let mut batches: Vec<ScissoredTextBatch> = Vec::new();
    let mut current: Vec<MetalTextVertex> = Vec::new();

    let flush = |clips: &ClipStack,
                 current: &mut Vec<MetalTextVertex>,
                 batches: &mut Vec<ScissoredTextBatch>| {
        if current.is_empty() {
            return;
        }
        if let Some(scissor) = clips.active_scissor(dpi, drawable_size.0, drawable_size.1) {
            batches.push(ScissoredTextBatch {
                vertices: std::mem::take(current),
                scissor,
            });
        } else {
            current.clear();
        }
    };

    for cmd in &list.commands {
        let opacity = *opacity_stack.last().unwrap_or(&1.0);
        match cmd {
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
                clips.push(*rect);
            }
            DrawCommand::PopClip => {
                flush(&clips, &mut current, &mut batches);
                clips.pop();
            }
            DrawCommand::TextRun {
                origin,
                text,
                font_size,
                color,
            } => {
                if clips
                    .active_scissor(dpi, drawable_size.0, drawable_size.1)
                    .is_none()
                {
                    continue;
                }
                let c = color_to_linear(*color, opacity);
                let shaped = text_engine.shape_line_cached_polarity(
                    text,
                    default_style,
                    *font_size,
                    dpi,
                    crate::encoders::frame::unified::is_light_on_dark(*color),
                );
                let ox = (origin.0 * dpi).round() / dpi;
                let oy = (origin.1 * dpi).round() / dpi;
                for g in &shaped.glyphs {
                    let r = &g.region;
                    let rect = Rect::new(
                        ox + g.x,
                        oy + g.y,
                        r.width as f32 * g.scale / dpi,
                        r.height as f32 * g.scale / dpi,
                    );
                    push_metal_glyph_quad(
                        &mut current,
                        rect,
                        (r.u0, r.v0, r.u1, r.v1),
                        viewport,
                        c,
                    );
                }
            }
            DrawCommand::StyledTextRun {
                origin,
                text,
                font_size,
                style,
                color,
            } => {
                if clips
                    .active_scissor(dpi, drawable_size.0, drawable_size.1)
                    .is_none()
                {
                    continue;
                }
                let c = color_to_linear(*color, opacity);
                let shaped = text_engine.shape_line_cached_polarity(
                    text,
                    map_text_style(*style),
                    *font_size,
                    dpi,
                    crate::encoders::frame::unified::is_light_on_dark(*color),
                );
                let ox = (origin.0 * dpi).round() / dpi;
                let oy = (origin.1 * dpi).round() / dpi;
                for g in &shaped.glyphs {
                    let r = &g.region;
                    let rect = Rect::new(
                        ox + g.x,
                        oy + g.y,
                        r.width as f32 * g.scale / dpi,
                        r.height as f32 * g.scale / dpi,
                    );
                    push_metal_glyph_quad(
                        &mut current,
                        rect,
                        (r.u0, r.v0, r.u1, r.v1),
                        viewport,
                        c,
                    );
                }
            }
            DrawCommand::AlignedTextRun {
                rect,
                text,
                font_size,
                style,
                align,
                color,
            } => {
                if clips
                    .active_scissor(dpi, drawable_size.0, drawable_size.1)
                    .is_none()
                {
                    continue;
                }
                let c = color_to_linear(*color, opacity);
                let shaped = text_engine.shape_line_cached_polarity(
                    text,
                    map_text_style(*style),
                    *font_size,
                    dpi,
                    crate::encoders::frame::unified::is_light_on_dark(*color),
                );
                let ox = (match align {
                    TextAlign::Start => rect.x,
                    TextAlign::Center => rect.x + (rect.width - shaped.width) * 0.5,
                    TextAlign::End => rect.x + rect.width - shaped.width,
                } * dpi)
                    .round()
                    / dpi;
                let oy = ((rect.y + (rect.height - shaped.line_height) * 0.5) * dpi).round() / dpi;
                for g in &shaped.glyphs {
                    let r = &g.region;
                    let gr = Rect::new(
                        ox + g.x,
                        oy + g.y,
                        r.width as f32 * g.scale / dpi,
                        r.height as f32 * g.scale / dpi,
                    );
                    push_metal_glyph_quad(&mut current, gr, (r.u0, r.v0, r.u1, r.v1), viewport, c);
                }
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
                if clips
                    .active_scissor(dpi, drawable_size.0, drawable_size.1)
                    .is_none()
                {
                    continue;
                }
                let c = color_to_linear(*color, opacity);
                let base = text_engine.shape_line_cached_polarity(
                    text,
                    map_text_style(*style),
                    *font_size,
                    dpi,
                    crate::encoders::frame::unified::is_light_on_dark(*color),
                );
                let shaped = base.with_letter_spacing(*letter_spacing);
                let ox = (match align {
                    TextAlign::Start => rect.x,
                    TextAlign::Center => rect.x + (rect.width - shaped.width) * 0.5,
                    TextAlign::End => rect.x + rect.width - shaped.width,
                } * dpi)
                    .round()
                    / dpi;
                let oy = ((rect.y + (rect.height - shaped.line_height) * 0.5) * dpi).round() / dpi;
                for g in &shaped.glyphs {
                    let r = &g.region;
                    let gr = Rect::new(
                        ox + g.x,
                        oy + g.y,
                        r.width as f32 * g.scale / dpi,
                        r.height as f32 * g.scale / dpi,
                    );
                    push_metal_glyph_quad(&mut current, gr, (r.u0, r.v0, r.u1, r.v1), viewport, c);
                }
            }
            DrawCommand::Icon { rect, name, color } => {
                if clips
                    .active_scissor(dpi, drawable_size.0, drawable_size.1)
                    .is_none()
                {
                    continue;
                }
                if let Some(icon) = VectorIcon::from_name(name) {
                    let size_px = rect.width.min(rect.height).max(4.0);
                    let r = text_engine.rasterize_icon(icon, size_px, dpi);
                    if r.width > 0 && r.height > 0 {
                        let iw = r.width as f32 / dpi;
                        let ih = r.height as f32 / dpi;
                        let ir = Rect::new(
                            ((rect.x + (rect.width - iw) * 0.5) * dpi).round() / dpi,
                            ((rect.y + (rect.height - ih) * 0.5) * dpi).round() / dpi,
                            iw,
                            ih,
                        );
                        push_metal_glyph_quad(
                            &mut current,
                            ir,
                            (r.u0, r.v0, r.u1, r.v1),
                            viewport,
                            color_to_linear(*color, opacity),
                        );
                    }
                }
            }
            _ => {}
        }
    }
    flush(&clips, &mut current, &mut batches);
    batches
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use super::build_scissored_text_batches;
    use crate::pipelines::text::{native::TextPipeline, MetalTextVertex};
    use crate::scissor::apply_scissor;
    use astra_render::DisplayList;
    use astra_text::{FontStyle, TextEngine};
    use metal::{
        Device, MTLOrigin, MTLPrimitiveType, MTLRegion, MTLResourceOptions, MTLSize,
        RenderCommandEncoderRef, Texture,
    };

    /// Uploads a tightly packed `R8Unorm` CPU glyph atlas buffer into `atlas_tex`.
    pub fn upload_atlas_r8(atlas_tex: &Texture, width: u64, height: u64, pixels: &[u8]) {
        if pixels.len() < (width * height) as usize {
            return;
        }
        let region = MTLRegion {
            origin: MTLOrigin { x: 0, y: 0, z: 0 },
            size: MTLSize {
                width,
                height,
                depth: 1,
            },
        };
        atlas_tex.replace_region(region, 0, pixels.as_ptr().cast(), width);
    }

    /// Uploads only the minimal dirty bounding box of `text_engine.atlas()` to `atlas_tex`
    /// (typically 1–2 KB instead of the full 1 MB atlas) and clears the dirty flag.
    pub fn upload_atlas_r8_dirty(atlas_tex: &Texture, text_engine: &mut TextEngine) {
        let Some(rect) = text_engine.atlas().dirty_rect() else {
            return;
        };
        let atlas = text_engine.atlas();
        let w = atlas.width();
        let start = (rect.y as usize) * (w as usize) + (rect.x as usize);
        let pixels = atlas.pixels();
        if start >= pixels.len() {
            text_engine.atlas_mut().clear_dirty();
            return;
        }
        let region = MTLRegion {
            origin: MTLOrigin {
                x: u64::from(rect.x),
                y: u64::from(rect.y),
                z: 0,
            },
            size: MTLSize {
                width: u64::from(rect.width),
                height: u64::from(rect.height),
                depth: 1,
            },
        };
        atlas_tex.replace_region(region, 0, pixels[start..].as_ptr().cast(), u64::from(w));
        text_engine.atlas_mut().clear_dirty();
    }

    /// Uploads `vertices` into a shared Metal buffer and encodes a textured glyph draw call.
    pub fn encode_text_draw(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &TextPipeline,
        atlas_tex: &Texture,
        vertices: &[MetalTextVertex],
    ) {
        if vertices.is_empty() {
            return;
        }
        let byte_len = std::mem::size_of_val(vertices) as u64;
        let ptr = vertices.as_ptr().cast::<std::ffi::c_void>();
        let buffer =
            device.new_buffer_with_data(ptr, byte_len, MTLResourceOptions::StorageModeShared);
        encoder.set_render_pipeline_state(&pipeline.state);
        encoder.set_vertex_buffer(0, Some(&buffer), 0);
        encoder.set_fragment_texture(0, Some(atlas_tex));
        encoder.set_fragment_sampler_state(0, Some(&pipeline.sampler));
        encoder.draw_primitives_instanced(
            MTLPrimitiveType::TriangleStrip,
            0,
            4,
            vertices.len() as u64,
        );
    }

    /// Per-frame parameters for [`encode_display_list_text`].
    pub struct TextFrameParams<'a> {
        pub list: &'a DisplayList,
        pub text_engine: &'a mut TextEngine,
        pub default_style: FontStyle,
        pub viewport: (f32, f32),
        pub scale_factor: f32,
        pub drawable_size: (u64, u64),
    }

    /// Uploads `vertices` into `ring` and encodes a textured glyph draw call with zero buffer allocation.
    pub fn encode_text_draw_ring(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &TextPipeline,
        atlas_tex: &Texture,
        ring: &mut crate::encoders::draw::native::MetalBufferRing,
        vertices: &[MetalTextVertex],
    ) {
        if vertices.is_empty() {
            return;
        }
        let (buffer, offset) = ring.upload(device, vertices);
        encoder.set_render_pipeline_state(&pipeline.state);
        encoder.set_vertex_buffer(0, Some(buffer), offset);
        encoder.set_fragment_texture(0, Some(atlas_tex));
        encoder.set_fragment_sampler_state(0, Some(&pipeline.sampler));
        encoder.draw_primitives_instanced(
            MTLPrimitiveType::TriangleStrip,
            0,
            4,
            vertices.len() as u64,
        );
    }

    /// Shapes all text/icon commands in `frame.list`, syncs the `R8Unorm` atlas if dirty, and encodes via `ring`.
    pub fn encode_display_list_text_ring(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &TextPipeline,
        atlas_tex: &Texture,
        ring: &mut crate::encoders::draw::native::MetalBufferRing,
        frame: TextFrameParams<'_>,
    ) -> usize {
        let batches = build_scissored_text_batches(
            frame.list,
            frame.text_engine,
            frame.default_style,
            frame.viewport,
            frame.scale_factor,
            frame.drawable_size,
        );
        if frame.text_engine.atlas().is_dirty() {
            let atlas = frame.text_engine.atlas();
            upload_atlas_r8(
                atlas_tex,
                u64::from(atlas.width()),
                u64::from(atlas.height()),
                atlas.pixels(),
            );
            frame.text_engine.atlas_mut().clear_dirty();
        }
        let count = batches.len();
        for batch in batches {
            apply_scissor(encoder, batch.scissor);
            encode_text_draw_ring(device, encoder, pipeline, atlas_tex, ring, &batch.vertices);
        }
        count
    }

    /// Shapes all text/icon commands in `frame.list`, syncs the `R8Unorm` atlas if dirty, and encodes Metal draws.
    pub fn encode_display_list_text(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &TextPipeline,
        atlas_tex: &Texture,
        frame: TextFrameParams<'_>,
    ) -> usize {
        let batches = build_scissored_text_batches(
            frame.list,
            frame.text_engine,
            frame.default_style,
            frame.viewport,
            frame.scale_factor,
            frame.drawable_size,
        );
        if frame.text_engine.atlas().is_dirty() {
            let atlas = frame.text_engine.atlas();
            upload_atlas_r8(
                atlas_tex,
                u64::from(atlas.width()),
                u64::from(atlas.height()),
                atlas.pixels(),
            );
            frame.text_engine.atlas_mut().clear_dirty();
        }
        let count = batches.len();
        for batch in batches {
            apply_scissor(encoder, batch.scissor);
            encode_text_draw(device, encoder, pipeline, atlas_tex, &batch.vertices);
        }
        count
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::pipelines::text::native::TextPipeline;
        use metal::MTLPixelFormat;

        #[test]
        fn upload_atlas_r8_writes_into_metal_texture() {
            let device = Device::system_default().expect("Metal device");
            let tex = TextPipeline::create_atlas_texture(&device, 64, 64);
            let pixels = vec![200u8; 64 * 64];
            upload_atlas_r8(&tex, 64, 64, &pixels);
            assert_eq!(tex.pixel_format(), MTLPixelFormat::R8Unorm);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_metal_glyph_quad_emits_one_instanced_glyph() {
        let mut verts = Vec::new();
        push_metal_glyph_quad(
            &mut verts,
            Rect::new(10.0, 20.0, 12.0, 16.0),
            (0.0, 0.0, 0.25, 0.5),
            (200.0, 100.0),
            ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        );
        assert_eq!(verts.len(), 1);
        assert_eq!(verts[0].uv_rect, [0.0, 0.0, 0.25, 0.5]);
    }
}
