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

/// Batches text, pre-positioned glyph runs and icons in `list`.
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
            DrawCommand::GlyphRun { origin, run, color } => {
                use crate::encoders::frame::unified::{is_light_on_dark, push_glyphs};
                if clips
                    .active_scissor(dpi, drawable_size.0, drawable_size.1)
                    .is_none()
                {
                    continue;
                }
                let glyphs = text_engine.rasterize_glyph_run(
                    &run.font,
                    run.positions(*origin),
                    dpi,
                    is_light_on_dark(*color),
                );
                let tint = color_to_linear(*color, opacity);
                push_glyphs(&mut current, &glyphs, (0.0, 0.0), tint, viewport, dpi);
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
pub mod native;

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
