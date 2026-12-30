use super::*;

const EDITOR_FONT: f32 = 13.0;
const EDITOR_LINE_H: f32 = 20.0;
const EDITOR_CHAR_W: f32 = EDITOR_FONT * 0.6;
const EDITOR_PAD_Y: f32 = 8.0;

struct EditorPaintCtx {
    rect_x: f32,
    fg: ColorRgba,
    accent: ColorRgba,
    gutter_w: f32,
    text_x: f32,
    text_w: f32,
}

impl EditorPaintCtx {
    fn new(rect: Rect, theme: &ThemeTokens) -> Self {
        let (gutter_w, pad_x) = (38.0_f32.min((rect.width * 0.25).max(0.0)), 8.0_f32);
        Self {
            rect_x: rect.x,
            fg: to_rgba(theme.foreground),
            accent: to_rgba(theme.accent),
            gutter_w,
            text_x: rect.x + gutter_w + pad_x,
            text_w: (rect.width - gutter_w - pad_x * 2.0).max(0.0),
        }
    }
}

fn push_mono(
    dl: &mut DisplayList,
    rect: Rect,
    text: String,
    font_size: f32,
    align: TextAlign,
    color: ColorRgba,
) {
    dl.push(DrawCommand::AlignedTextRun {
        rect,
        text,
        font_size,
        style: TextWeightStyle::Mono,
        align,
        color,
    });
}

/// Paints a clipped multi-line text editor with line-number gutter, selection highlights,
/// and focus caret into `dl`.
pub fn paint_text_editor(
    rect: Rect,
    placeholder: &str,
    state: Option<&EditableTextState>,
    focused: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let ctx = EditorPaintCtx::new(rect, theme);
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius: 8.0,
        color: to_rgba(theme.surface),
    });
    dl.push(DrawCommand::RoundedBorder {
        rect,
        radius: 8.0,
        width: if focused { 1.5 } else { 1.0 },
        color: if focused {
            ctx.accent
        } else {
            with_alpha(ctx.fg, 0.25)
        },
    });

    dl.push(DrawCommand::PushClip { rect });
    if ctx.gutter_w > 0.0 {
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(rect.x, rect.y, ctx.gutter_w, rect.height),
            color: with_alpha(ctx.fg, 0.04),
        });
        let sep_x = rect.x + ctx.gutter_w;
        dl.push(DrawCommand::Hairline {
            x0: sep_x,
            y0: rect.y,
            x1: sep_x,
            y1: rect.y + rect.height,
            color: with_alpha(ctx.fg, 0.12),
        });
    }

    let raw_text = state.map_or("", |s| s.text.as_str());
    let has_preedit = state
        .and_then(|s| s.ime_preedit.as_deref())
        .is_some_and(|p| !p.is_empty());

    if raw_text.is_empty() && !has_preedit {
        paint_gutter_number(rect.y + EDITOR_PAD_Y, 1, &ctx, dl);
        if !placeholder.is_empty() {
            let r = Rect::new(ctx.text_x, rect.y + EDITOR_PAD_Y, ctx.text_w, EDITOR_LINE_H);
            push_mono(
                dl,
                r,
                placeholder.to_owned(),
                EDITOR_FONT,
                TextAlign::Start,
                with_alpha(ctx.fg, 0.45),
            );
        }
    } else {
        let selection = state.and_then(EditableTextState::selected_range);
        let mut offset = 0usize;
        for (idx, line) in raw_text.split('\n').enumerate() {
            let (line_start, line_end) = (offset, offset + line.len());
            offset = line_end + 1;
            let y = rect.y + EDITOR_PAD_Y + idx as f32 * EDITOR_LINE_H;
            if y > rect.y + rect.height {
                break;
            }
            paint_gutter_number(y, idx + 1, &ctx, dl);
            if let Some(sel) = selection {
                paint_line_selection(line, (line_start, line_end), sel, y, &ctx, dl);
            }
            let text = line_with_preedit(line, line_start, line_end, state);
            if !text.is_empty() {
                push_mono(
                    dl,
                    Rect::new(ctx.text_x, y, ctx.text_w, EDITOR_LINE_H),
                    text,
                    EDITOR_FONT,
                    TextAlign::Start,
                    ctx.fg,
                );
            }
        }
    }

    if focused {
        let (caret_line, caret_col) = caret_line_col(state);
        let cy = rect.y + EDITOR_PAD_Y + caret_line as f32 * EDITOR_LINE_H + 2.0;
        if cy < rect.y + rect.height {
            dl.push(DrawCommand::FillRect {
                rect: Rect::new(
                    ctx.text_x + caret_col as f32 * EDITOR_CHAR_W,
                    cy,
                    1.5,
                    EDITOR_LINE_H - 4.0,
                ),
                color: ctx.accent,
            });
        }
    }
    dl.push(DrawCommand::PopClip);
}

fn paint_gutter_number(y: f32, line_num: usize, ctx: &EditorPaintCtx, dl: &mut DisplayList) {
    if ctx.gutter_w > 6.0 {
        let r = Rect::new(
            ctx.rect_x + 2.0,
            y,
            (ctx.gutter_w - 8.0).max(0.0),
            EDITOR_LINE_H,
        );
        push_mono(
            dl,
            r,
            line_num.to_string(),
            EDITOR_FONT - 1.5,
            TextAlign::End,
            with_alpha(ctx.fg, 0.42),
        );
    }
}

fn paint_line_selection(
    line: &str,
    line_span: (usize, usize),
    sel_span: (usize, usize),
    y: f32,
    ctx: &EditorPaintCtx,
    dl: &mut DisplayList,
) {
    let ((line_start, line_end), (sel_start, sel_end)) = (line_span, sel_span);
    if sel_end < line_start
        || sel_start > line_end
        || (sel_start == line_end && sel_end == line_end)
    {
        return;
    }
    let rel_start = sel_start.saturating_sub(line_start).min(line.len());
    let rel_end = sel_end.saturating_sub(line_start).min(line.len());
    let x0 = line.get(..rel_start).map_or(0, |s| s.chars().count()) as f32 * EDITOR_CHAR_W;
    let mut x1 = line.get(..rel_end).map_or(0, |s| s.chars().count()) as f32 * EDITOR_CHAR_W;
    if sel_end > line_end {
        x1 += EDITOR_CHAR_W * 0.6;
    }
    if x1 > x0 {
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(ctx.text_x + x0, y + 1.0, x1 - x0, EDITOR_LINE_H - 2.0),
            color: with_alpha(ctx.accent, 0.32),
        });
    }
}

fn line_with_preedit(
    line: &str,
    line_start: usize,
    line_end: usize,
    state: Option<&EditableTextState>,
) -> String {
    let Some(ed) = state else {
        return line.to_owned();
    };
    let Some(pre) = ed.ime_preedit.as_deref().filter(|p| !p.is_empty()) else {
        return line.to_owned();
    };
    let cursor = ed.cursor.min(ed.text.len());
    if cursor >= line_start && cursor <= line_end {
        let rel = (cursor - line_start).min(line.len());
        if line.is_char_boundary(rel) {
            return format!("{}{}{}", &line[..rel], pre, &line[rel..]);
        }
    }
    line.to_owned()
}

fn caret_line_col(state: Option<&EditableTextState>) -> (usize, usize) {
    let Some(ed) = state else { return (0, 0) };
    let prefix = ed.text.get(..ed.cursor.min(ed.text.len())).unwrap_or("");
    let line = prefix.bytes().filter(|&b| b == b'\n').count();
    let line_start = prefix.rfind('\n').map_or(0, |i| i + 1);
    (
        line,
        prefix.get(line_start..).map_or(0, |s| s.chars().count()),
    )
}
