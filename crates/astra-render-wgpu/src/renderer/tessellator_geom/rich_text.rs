use super::*;

/// Parameters for tessellating a multi-span [`astra_render::DrawCommand::RichTextRun`].
pub(crate) struct RichRunParams<'a> {
    pub origin: (f32, f32),
    pub text: &'a str,
    pub font_size: f32,
    pub default_style: TextWeightStyle,
    pub default_color: ColorRgba,
    pub spans: &'a [RichSpan],
    pub opacity: f32,
}

/// Tessellates a multi-span rich text run: per-span backgrounds/code pills, shaped glyphs,
/// solid underlines, diagnostic wavy squiggles, and strikethroughs in exact painter order.
pub(crate) fn push_rich_text_run(
    out: &mut Vec<Vertex>,
    params: RichRunParams<'_>,
    text_engine: &mut TextEngine,
    surface: SurfaceMetrics,
) {
    let segs = resolve_rich_segments(
        params.text,
        params.default_style,
        params.default_color,
        params.spans,
    );
    let baseline_y = params.origin.1 + params.font_size * 0.88;
    let strike_y = params.origin.1 + params.font_size * 0.52;

    // Fast path: when every segment shares the same font style and has no pill background
    // (common for syntax-highlighted code lines & search matches), shape the whole line ONCE
    // so ligatures/kerning stay intact and we avoid 10–25x HarfBuzz calls per line.
    let single_pass = !segs.is_empty()
        && segs
            .iter()
            .all(|s| s.style == params.default_style && s.background.is_none());
    if single_pass {
        let shaped = text_engine.shape_line_cached(
            params.text,
            map_text_style(params.default_style),
            params.font_size,
            surface.dpi,
        );
        let mut seg_idx = 0usize;
        let mut seg_end = segs[0].slice.len();
        for g in &shaped.glyphs {
            while seg_idx + 1 < segs.len() && g.byte_index >= seg_end {
                seg_idx += 1;
                seg_end += segs[seg_idx].slice.len();
            }
            let seg = &segs[seg_idx];
            let gw = g.region.width as f32 * g.scale / surface.dpi;
            let gh = g.region.height as f32 * g.scale / surface.dpi;
            let r = Rect::new(params.origin.0 + g.x, params.origin.1 + g.y, gw, gh);
            push_glyph_quad(
                out,
                r,
                scale_alpha(seg.color, params.opacity),
                [g.region.u0, g.region.v0, g.region.u1, g.region.v1],
                surface,
            );
        }
        let mut byte_pos = 0usize;
        for seg in &segs {
            let next_pos = byte_pos + seg.slice.len();
            if seg.decoration != TextDecoration::None {
                let x0 = params.origin.0 + shaped.x_for_byte(byte_pos);
                let x1 = params.origin.0 + shaped.x_for_byte(next_pos);
                push_text_decoration(
                    out,
                    seg.decoration,
                    x0,
                    (x1 - x0).max(0.0),
                    baseline_y,
                    strike_y,
                    scale_alpha(seg.decoration_color, params.opacity),
                    surface,
                );
            }
            byte_pos = next_pos;
        }
        return;
    }

    let mut cursor_x = params.origin.0;

    for seg in segs {
        let shaped = text_engine.shape_line_cached(
            seg.slice,
            map_text_style(seg.style),
            params.font_size,
            surface.dpi,
        );
        let pill_pad = if seg.background.is_some() && seg.background_radius > 0.0 {
            3.0
        } else {
            0.0
        };
        if let Some(bg) = seg.background {
            let bg_rect = Rect::new(
                cursor_x,
                params.origin.1 - 1.0,
                shaped.width + pill_pad * 2.0,
                shaped.line_height + 2.0,
            );
            push_sdf_quad(
                out,
                bg_rect,
                scale_alpha(bg, params.opacity),
                SdfParams {
                    radius: seg.background_radius,
                    param1: 0.0,
                    mode: 0.0,
                },
                surface,
            );
        }
        let text_x = cursor_x + pill_pad;
        push_glyphs(
            out,
            &shaped.glyphs,
            (text_x, params.origin.1),
            scale_alpha(seg.color, params.opacity),
            surface,
        );
        push_text_decoration(
            out,
            seg.decoration,
            text_x,
            shaped.width,
            baseline_y,
            strike_y,
            scale_alpha(seg.decoration_color, params.opacity),
            surface,
        );
        cursor_x += shaped.width + pill_pad * 2.0;
    }
}

#[allow(clippy::too_many_arguments)]
fn push_text_decoration(
    out: &mut Vec<Vertex>,
    decoration: TextDecoration,
    x0: f32,
    width: f32,
    baseline_y: f32,
    strike_y: f32,
    color: [f32; 4],
    surface: SurfaceMetrics,
) {
    if width <= 0.0 {
        return;
    }
    match decoration {
        TextDecoration::None => {}
        TextDecoration::Underline => {
            let y = baseline_y + 2.0;
            push_hairline_quad(out, HairlineSpec { x0, y0: y, x1: x0 + width, y1: y }, color, surface);
        }
        TextDecoration::Strikethrough => {
            push_hairline_quad(
                out,
                HairlineSpec { x0, y0: strike_y, x1: x0 + width, y1: strike_y },
                color,
                surface,
            );
        }
        TextDecoration::WavyUnderline => {
            push_wavy_underline(out, x0, width, baseline_y + 2.2, color, surface);
        }
    }
}

/// Emits a crisp anti-aliased diagnostic squiggle wave using compact SDF dots.
fn push_wavy_underline(
    out: &mut Vec<Vertex>,
    x0: f32,
    width: f32,
    y_mid: f32,
    color: [f32; 4],
    surface: SurfaceMetrics,
) {
    let step = 1.5_f32;
    let period = 4.5_f32;
    let amp = 1.15_f32;
    let dot = 1.35_f32;
    let mut dx = 0.0_f32;
    while dx < width {
        let phase = (dx / period) * std::f32::consts::TAU;
        let wy = y_mid + phase.sin() * amp;
        let r = Rect::new(x0 + dx, wy - dot * 0.5, dot, dot);
        push_sdf_quad(
            out,
            r,
            color,
            SdfParams { radius: dot * 0.5, param1: 0.0, mode: 0.0 },
            surface,
        );
        dx += step;
    }
}
