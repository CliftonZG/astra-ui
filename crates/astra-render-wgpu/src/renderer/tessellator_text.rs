//! Text-run and vector-icon tessellation helpers for [`crate::tessellator`].

use crate::tessellator::DrawBatch;
use crate::tessellator_geom::{
    map_text_style, push_glyph_quad, push_glyphs, push_rich_text_run, scale_alpha, RichRunParams,
    SurfaceMetrics,
};
use astra_render::{DrawCommand, Rect, TextAlign};
use astra_text::{FontStyle, TextEngine, VectorIcon};

#[allow(clippy::too_many_arguments)]
pub(crate) fn try_tessellate_text_or_icon(
    cmd: &DrawCommand,
    batches: &mut [DrawBatch],
    opacity: f32,
    surface: SurfaceMetrics,
    text_engine: &mut TextEngine,
    text_style: FontStyle,
) -> bool {
    let dpi = surface.dpi;
    match cmd {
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
            DrawCommand::GlyphRun { origin, run, color } => {
                let glyphs = text_engine.rasterize_glyph_run(
                    &run.font,
                    run.positions(*origin),
                    dpi,
                    false,
                );
                if let Some(batch) = batches.last_mut() {
                    let tint = scale_alpha(*color, opacity);
                    push_glyphs(&mut batch.vertices, &glyphs, (0.0, 0.0), tint, surface);
                }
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
                push_glyphs(out, &shaped.glyphs, *origin, c, surface);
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
                push_glyphs(out, &shaped.glyphs, *origin, c, surface);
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
                push_glyphs(out, &shaped.glyphs, (origin_x, origin_y), c, surface);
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
                push_glyphs(out, &shaped.glyphs, (origin_x, origin_y), c, surface);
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
        _ => return false,
    }
    true
}
