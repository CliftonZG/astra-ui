//! Optional CPU glyph blitting for [`RgbaCanvas`] using `astra-text`'s shaped lines and atlas.

use crate::raster::RgbaCanvas;
use astra_render::{
    resolve_rich_segments, ColorRgba, DisplayList, DrawCommand, Rect, RichSpan, TextAlign,
    TextDecoration, TextWeightStyle,
};
use astra_text::{FontStyle, TextEngine, VectorIcon};

fn map_style(style: TextWeightStyle) -> FontStyle {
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
    blit_glyphs(cv, engine, &shaped.glyphs, (ox, oy), run.scale, run.color);
}

fn blit_glyphs(
    cv: &mut RgbaCanvas,
    engine: &TextEngine,
    glyphs: &[astra_text::PositionedGlyph],
    (ox, oy): (f32, f32),
    scale: f32,
    color: ColorRgba,
) {
    let atlas = engine.atlas();
    let (aw, ah) = (atlas.width() as f32, atlas.height() as f32);
    for g in glyphs {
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
            ((ox + g.x) * scale).round() as i32,
            ((oy + g.y) * scale).round() as i32,
        );
        cv.blit_mask(atlas.pixels(), aw as usize, src, dst, color);
    }
}

struct RichCpuRun<'a> {
    origin: (f32, f32),
    text: &'a str,
    font_size: f32,
    default_style: TextWeightStyle,
    default_color: ColorRgba,
    spans: &'a [RichSpan],
    scale: f32,
}

fn draw_rich_run(cv: &mut RgbaCanvas, engine: &mut TextEngine, run: RichCpuRun<'_>) {
    let segs = resolve_rich_segments(run.text, run.default_style, run.default_color, run.spans);
    let mut cursor_x = run.origin.0;
    let baseline_y = run.origin.1 + run.font_size * 0.88;
    let strike_y = run.origin.1 + run.font_size * 0.52;
    let s = |r: Rect| Rect::new(r.x * run.scale, r.y * run.scale, r.width * run.scale, r.height * run.scale);

    for seg in segs {
        let style = map_style(seg.style);
        let shaped = engine.shape_line_cached(seg.slice, style, run.font_size, run.scale);
        let pill_pad = if seg.background.is_some() && seg.background_radius > 0.0 { 3.0 } else { 0.0 };
        if let Some(bg) = seg.background {
            let r = Rect::new(cursor_x, run.origin.1 - 1.0, shaped.width + pill_pad * 2.0, shaped.line_height + 2.0);
            cv.fill_solid(s(r), seg.background_radius * run.scale, 0.0, bg);
        }
        let text_x = cursor_x + pill_pad;
        let inner = Run { text: seg.slice, style, size: run.font_size, scale: run.scale, color: seg.color };
        draw_run(cv, engine, &inner, &Placement::Origin(text_x, run.origin.1));
        draw_cpu_decoration(cv, seg.decoration, text_x, shaped.width, baseline_y, strike_y, run.scale, seg.decoration_color);
        cursor_x += shaped.width + pill_pad * 2.0;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_cpu_decoration(
    cv: &mut RgbaCanvas,
    decoration: TextDecoration,
    x0: f32,
    width: f32,
    baseline_y: f32,
    strike_y: f32,
    scale: f32,
    color: ColorRgba,
) {
    if width <= 0.0 {
        return;
    }
    match decoration {
        TextDecoration::None => {}
        TextDecoration::Underline => {
            let r = Rect::new(x0 * scale, (baseline_y + 2.0) * scale, width * scale, scale.max(1.0));
            cv.fill_solid(r, 0.0, 0.0, color);
        }
        TextDecoration::Strikethrough => {
            let r = Rect::new(x0 * scale, strike_y * scale, width * scale, scale.max(1.0));
            cv.fill_solid(r, 0.0, 0.0, color);
        }
        TextDecoration::WavyUnderline => {
            let (step, period, amp, dot) = (1.5_f32, 4.5_f32, 1.15_f32, 1.35_f32);
            let mut dx = 0.0_f32;
            while dx < width {
                let wy = baseline_y + 2.2 + (dx / period * std::f32::consts::TAU).sin() * amp;
                let r = Rect::new((x0 + dx) * scale, (wy - dot * 0.5) * scale, dot * scale, dot * scale);
                cv.fill_solid(r, dot * 0.5 * scale, 0.0, color);
                dx += step;
            }
        }
    }
}

fn draw_icon(cv: &mut RgbaCanvas, engine: &mut TextEngine, rect: Rect, name: &str, scale: f32, color: ColorRgba) {
    let Some(icon) = VectorIcon::from_name(name) else {
        return;
    };
    let dpi = scale.max(1.0);
    let size_px = rect.width.min(rect.height).max(4.0);
    let r = engine.rasterize_icon(icon, size_px, dpi);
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
    let dst_x = (rect.x * scale + (rect.width * scale - r.width as f32) * 0.5).round() as i32;
    let dst_y = (rect.y * scale + (rect.height * scale - r.height as f32) * 0.5).round() as i32;
    cv.blit_mask(atlas.pixels(), aw as usize, src, (dst_x, dst_y), color);
}

impl RgbaCanvas {
    /// Renders shapes, text, pre-positioned glyph runs and icons using `engine`.
    pub fn render_with_text(&mut self, list: &DisplayList, scale: f32, engine: &mut TextEngine, default_style: FontStyle) {
        self.render_inner(list, scale, |cv, cmd| match cmd {
            DrawCommand::GlyphRun { origin, run, color } => {
                let glyphs =
                    engine.rasterize_glyph_run(&run.font, run.positions(*origin), scale, false);
                blit_glyphs(cv, engine, &glyphs, (0.0, 0.0), scale, *color);
            }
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
            }
            | DrawCommand::TrackedTextRun {
                rect,
                text,
                font_size,
                style,
                align,
                color,
                ..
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
            DrawCommand::RichTextRun {
                origin,
                text,
                font_size,
                default_style,
                default_color,
                spans,
            } => {
                draw_rich_run(
                    cv,
                    engine,
                    RichCpuRun {
                        origin: *origin,
                        text: text.as_str(),
                        font_size: *font_size,
                        default_style: *default_style,
                        default_color: *default_color,
                        spans,
                        scale,
                    },
                );
            }
            DrawCommand::Icon { rect, name, color } => {
                draw_icon(cv, engine, *rect, name, scale, *color);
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
                cv.pixels.as_chunks::<4>().0.iter().any(|p| p[0] > 0),
                "glyph coverage should be blitted"
            );
        }
    }

    #[test]
    fn icon_command_blits_analytic_vector_icon_pixels() {
        let mut engine = TextEngine::new();
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::Icon {
            rect: Rect::new(4.0, 4.0, 16.0, 16.0),
            name: "folder".into(),
            color: ColorRgba { r: 0.2, g: 0.7, b: 1.0, a: 1.0 },
        });
        let mut cv = RgbaCanvas::new(48, 48, [0, 0, 0, 255]);
        cv.render_with_text(&dl, 2.0, &mut engine, FontStyle::Sans);
        // Analytic SDF vector icons require no system fonts, so pixels must always be lit.
        let lit = cv.pixels.as_chunks::<4>().0.iter().filter(|p| p[2] > 10).count();
        assert!(lit > 10, "expected folder icon pixels to be rasterized, got {lit}");
    }

    #[test]
    fn rich_text_run_paints_code_pill_and_wavy_squiggle() {
        let mut engine = TextEngine::new();
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::RichTextRun {
            origin: (4.0, 4.0),
            text: "let broken = 1;".into(),
            font_size: 13.0,
            default_style: TextWeightStyle::Mono,
            default_color: ColorRgba { r: 0.9, g: 0.9, b: 0.9, a: 1.0 },
            spans: vec![
                RichSpan::new(0, 3).code_pill(ColorRgba { r: 0.2, g: 0.3, b: 0.5, a: 0.8 }, 3.0),
                RichSpan::new(4, 10).wavy_underline(ColorRgba { r: 1.0, g: 0.2, b: 0.2, a: 1.0 }),
            ],
        });
        let mut cv = RgbaCanvas::new(160, 32, [0, 0, 0, 255]);
        cv.render_with_text(&dl, 1.0, &mut engine, FontStyle::Mono);
        let red_squiggle = cv.pixels.as_chunks::<4>().0.iter().filter(|p| p[0] > 180 && p[1] < 80).count();
        let pill_bg = cv.pixels.as_chunks::<4>().0.iter().filter(|p| p[2] > 70 && p[0] < 80).count();
        assert!(red_squiggle > 3, "expected red squiggle pixels, got {red_squiggle}");
        assert!(pill_bg > 10, "expected code pill bg pixels, got {pill_bg}");
    }
}
