//! Optional CPU glyph blitting for [`RgbaCanvas`] using `astra-text`'s shaped lines and atlas.

use crate::raster::RgbaCanvas;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_text::{FontStyle, TextEngine, VectorIcon};

fn map_style(style: TextWeightStyle) -> FontStyle {
    match style {
        TextWeightStyle::Sans => FontStyle::Sans,
        TextWeightStyle::SansMedium => FontStyle::SansMedium,
        TextWeightStyle::SansBold => FontStyle::SansBold,
        TextWeightStyle::Mono => FontStyle::Mono,
        TextWeightStyle::MonoBold => FontStyle::MonoBold,
        TextWeightStyle::MonoItalic => FontStyle::MonoItalic,
        TextWeightStyle::Display => FontStyle::Display,
    }
}

enum Placement {
    Origin(f32, f32),
    Aligned(Rect, TextAlign),
}

struct Run<'a> {
    text: &'a str,
    style: FontStyle,
    size: f32,
    scale: f32,
    color: ColorRgba,
}

fn draw_run(cv: &mut RgbaCanvas, engine: &mut TextEngine, run: &Run<'_>, place: &Placement) {
    let shaped = engine.shape_line_cached(run.text, run.style, run.size, run.scale);
    let (ox, oy) = match place {
        Placement::Origin(x, y) => (*x, *y),
        Placement::Aligned(r, align) => {
            let x = match align {
                TextAlign::Start => r.x,
                TextAlign::Center => r.x + (r.width - shaped.width) * 0.5,
                TextAlign::End => r.x + r.width - shaped.width,
            };
            (x, r.y + (r.height - shaped.line_height) * 0.5)
        }
    };
    let atlas = engine.atlas();
    let (aw, ah) = (atlas.width() as f32, atlas.height() as f32);
    for g in &shaped.glyphs {
        let r = &g.region;
        if r.width == 0 || r.height == 0 {
            continue;
        }
        let src = (
            (r.u0 * aw).round() as usize,
            (r.v0 * ah).round() as usize,
            r.width as usize,
            r.height as usize,
        );
        let dst = (
            ((ox + g.x) * run.scale).round() as i32,
            ((oy + g.y) * run.scale).round() as i32,
        );
        cv.blit_mask(atlas.pixels(), aw as usize, src, dst, run.color);
    }
}

impl RgbaCanvas {
    /// Renders shapes plus `TextRun` / `StyledTextRun` / `AlignedTextRun` glyphs from `engine`.
    pub fn render_with_text(
        &mut self,
        list: &DisplayList,
        scale: f32,
        engine: &mut TextEngine,
        default_style: FontStyle,
    ) {
        self.render_inner(list, scale, |cv, cmd| match cmd {
            DrawCommand::TextRun {
                origin,
                text,
                font_size,
                color,
            } => {
                let run = Run {
                    text,
                    style: default_style,
                    size: *font_size,
                    scale,
                    color: *color,
                };
                draw_run(cv, engine, &run, &Placement::Origin(origin.0, origin.1));
            }
            DrawCommand::StyledTextRun {
                origin,
                text,
                font_size,
                style,
                color,
            } => {
                let run = Run {
                    text,
                    style: map_style(*style),
                    size: *font_size,
                    scale,
                    color: *color,
                };
                draw_run(cv, engine, &run, &Placement::Origin(origin.0, origin.1));
            }
            DrawCommand::AlignedTextRun {
                rect,
                text,
                font_size,
                style,
                align,
                color,
            } => {
                let run = Run {
                    text,
                    style: map_style(*style),
                    size: *font_size,
                    scale,
                    color: *color,
                };
                draw_run(cv, engine, &run, &Placement::Aligned(*rect, *align));
            }
            DrawCommand::Icon { rect, name, color } => {
                let Some(icon) = VectorIcon::from_name(name) else {
                    return;
                };
                let size = rect.width.min(rect.height).max(4.0);
                let r = engine.rasterize_icon(icon, size, scale);
                if r.width == 0 || r.height == 0 {
                    return;
                }
                let atlas = engine.atlas();
                let (aw, ah) = (atlas.width() as f32, atlas.height() as f32);
                let src = (
                    (r.u0 * aw).round() as usize,
                    (r.v0 * ah).round() as usize,
                    r.width as usize,
                    r.height as usize,
                );
                let dst = (
                    ((rect.x + rect.width * 0.5) * scale - r.width as f32 * 0.5).round() as i32,
                    ((rect.y + rect.height * 0.5) * scale - r.height as f32 * 0.5).round() as i32,
                );
                cv.blit_mask(atlas.pixels(), aw as usize, src, dst, *color);
            }
            _ => {}
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_run_paints_glyph_pixels_when_a_system_font_exists() {
        let mut engine = TextEngine::new();
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::TextRun {
            origin: (2.0, 2.0),
            text: "Hi".into(),
            font_size: 14.0,
            color: ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        });
        let mut cv = RgbaCanvas::new(40, 24, [0, 0, 0, 255]);
        cv.render_with_text(&dl, 1.0, &mut engine, FontStyle::Sans);
        let shaped = engine.shape_line_cached("Hi", FontStyle::Sans, 14.0, 1.0);
        if !shaped.glyphs.is_empty() {
            assert!(
                cv.pixels.chunks_exact(4).any(|p| p[0] > 0),
                "glyph coverage should be blitted"
            );
        }
    }
}
