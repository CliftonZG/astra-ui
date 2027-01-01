use super::{renderer, Formula, Layout};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Glyph, GlyphRun, Rect, TextAlign};
use astra_style_layout::Color;
use renderer::Shape;
use std::sync::{Arc, OnceLock};

/// Paint a precomputed layout at a canvas-local top left. This also accepts
/// layouts from [`renderer::layout_nodes`] with application-defined macros.
pub fn paint_layout(ctx: &mut DrawCtx<'_>, layout: &Layout, x: f32, y: f32, color: Color) {
    let origin = (ctx.rect.x + x, ctx.rect.y + y);
    emit(ctx.dl, layout, origin, 1.0, <[f32; 4]>::from(color).into());
}

pub(crate) fn paint_in(
    dl: &mut DisplayList,
    formula: &Formula,
    rect: Rect,
    align: TextAlign,
    color: ColorRgba,
) {
    if rect.is_empty() {
        return;
    }
    let scale = (rect.width / formula.width)
        .min(rect.height / formula.height)
        .min(1.0);
    let extra = rect.width - formula.width * scale;
    let dx = match align {
        TextAlign::Start => 0.0,
        TextAlign::Center => extra * 0.5,
        TextAlign::End => extra,
    };
    let x = rect.x + dx + scale;
    let y = rect.y + (rect.height - formula.height * scale) * 0.5 + formula.top * scale;
    dl.push(DrawCommand::PushClip { rect });
    emit(dl, &formula.layout, (x, y), scale, color);
    dl.push(DrawCommand::PopClip);
}

fn emit(
    dl: &mut DisplayList,
    layout: &Layout,
    origin: (f32, f32),
    scale: f32,
    foreground: ColorRgba,
) {
    let mut glyphs = Vec::new();
    let mut ink = foreground;
    for item in &layout.items {
        let color = item.color.map_or(foreground, |[r, g, b]| ColorRgba {
            r: f32::from(r) / 255.0,
            g: f32::from(g) / 255.0,
            b: f32::from(b) / 255.0,
            a: foreground.a,
        });
        if color != ink || !matches!(item.shape, Shape::Glyph { .. }) {
            flush(dl, origin, ink, &mut glyphs);
            ink = color;
        }
        match item.shape {
            Shape::Glyph {
                id,
                x,
                y,
                font_size,
            } => glyphs.push(Glyph {
                id,
                x: x * scale,
                y: y * scale,
                font_size: font_size * scale,
            }),
            Shape::Rule {
                x,
                y,
                width,
                height,
            } => dl.push(DrawCommand::FillRect {
                rect: Rect::new(
                    origin.0 + x * scale,
                    origin.1 + y * scale,
                    width * scale,
                    height * scale,
                ),
                color,
            }),
            Shape::Line {
                start,
                end,
                thickness,
            } => dl.push(DrawCommand::Line {
                start: (origin.0 + start.0 * scale, origin.1 + start.1 * scale),
                end: (origin.0 + end.0 * scale, origin.1 + end.1 * scale),
                width: thickness * scale,
                color,
            }),
        }
    }
    flush(dl, origin, ink, &mut glyphs);
}

fn flush(dl: &mut DisplayList, origin: (f32, f32), color: ColorRgba, glyphs: &mut Vec<Glyph>) {
    if glyphs.is_empty() {
        return;
    }
    static FONT: OnceLock<Arc<[u8]>> = OnceLock::new();
    let font = FONT.get_or_init(|| Arc::from(renderer::MATH_FONT));
    dl.push(DrawCommand::GlyphRun {
        origin,
        run: GlyphRun::new(Arc::clone(font), std::mem::take(glyphs)),
        color,
    });
}
