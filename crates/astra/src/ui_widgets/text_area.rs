//! Wrapping, gutterless multi-line [`TextArea`] widget (`text_area(...)`) for AI composers,
//! commit messages, and Launchpad notes.
//!
//! Unlike [`crate::rich_widgets::TextEditor`] (monospace code buffer with a line-number gutter),
//! `TextArea` wraps prose cleanly to the box width using real shaped glyph widths, paints
//! selection highlights, IME preedit underline, and focus ring/caret, and exposes a vertical
//! scroll offset when lines exceed the viewport height.

use crate::measure::measure_label_width;
use crate::text_layout::{resolve_font_style, wrap_text_lines, WrapOptions};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign};
use astra_style_layout::{Color, ThemeTokens};
use astra_text::TextEngine;
use astra_widgets::{EditableTextState, View, ViewId, ViewModifier, ViewNode};

fn to_rgba(c: Color) -> ColorRgba {
    ColorRgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn with_alpha(c: ColorRgba, a: f32) -> ColorRgba {
    ColorRgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a,
    }
}

/// Declarative gutterless wrapping multi-line prose input (e.g. AI prompt, commit box).
#[derive(Debug, Clone, PartialEq)]
pub struct TextArea {
    pub placeholder: String,
    pub width: f32,
    pub height: f32,
    pub font_size: f32,
    pub max_lines: Option<usize>,
}

impl TextArea {
    #[must_use]
    pub fn new(placeholder: impl Into<String>, width: f32, height: f32) -> Self {
        Self {
            placeholder: placeholder.into(),
            width: width.max(1.0),
            height: height.max(1.0),
            font_size: 13.5,
            max_lines: None,
        }
    }

    #[must_use]
    pub fn font_size(mut self, px: f32) -> Self {
        self.font_size = px.max(8.0);
        self
    }

    #[must_use]
    pub fn max_lines(mut self, lines: usize) -> Self {
        self.max_lines = Some(lines.max(1));
        self
    }
}

impl View for TextArea {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let max_s = self.max_lines.map_or(0, |n| n);
        let label = format!(
            "{:.1},{:.1},{:.1},{max_s}|{}",
            self.width, self.height, self.font_size, self.placeholder
        );
        ViewNode {
            id,
            kind: "TextArea".into(),
            label: Some(label.into()),
            spacing: 0.0,
            modifiers: ViewModifier {
                font_size: Some(self.font_size),
                ..ViewModifier::default()
            },
            children: Vec::new(),
        }
    }
}

/// Creates a gutterless, word-wrapping multi-line [`TextArea`].
#[must_use]
pub fn text_area(placeholder: impl Into<String>, width: f32, height: f32) -> TextArea {
    TextArea::new(placeholder, width, height)
}

/// Decodes a serialized [`TextArea`] label (`"{w:.1},{h:.1},{font:.1},{max_lines}|{placeholder}"`).
#[must_use]
pub fn decode_textarea_spec(raw: &str) -> (f32, f32, f32, Option<usize>, &str) {
    if let Some((head, placeholder)) = raw.split_once('|') {
        let mut p = head.split(',');
        let w = p.next().and_then(|s| s.parse().ok()).unwrap_or(320.0);
        let h = p.next().and_then(|s| s.parse().ok()).unwrap_or(84.0);
        let fs = p.next().and_then(|s| s.parse().ok()).unwrap_or(13.5);
        let max = p
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&n| n > 0);
        return (w, h, fs, max, placeholder);
    }
    (320.0, 84.0, 13.5, None, raw)
}

pub(crate) struct TextAreaPaintCtx<'a> {
    pub node: &'a ViewNode,
    pub rect: Rect,
    pub radius: f32,
    pub raw_label: &'a str,
    pub text_col: ColorRgba,
    pub explicit_bg: Option<ColorRgba>,
    pub focused: bool,
    pub theme: &'a ThemeTokens,
    pub text_state: Option<&'a EditableTextState>,
    pub text_engine: Option<&'a mut TextEngine>,
}

/// Paints a clipped, gutterless word-wrapping multi-line prose input with selection, IME preedit,
/// and auto-scrolled focus caret into `dl`.
pub(crate) fn paint_text_area(ctx: TextAreaPaintCtx<'_>, dl: &mut DisplayList) {
    let TextAreaPaintCtx {
        node,
        rect,
        radius,
        raw_label,
        text_col,
        explicit_bg,
        focused,
        theme,
        text_state,
        mut text_engine,
    } = ctx;
    let (_, _, spec_fs, max_lines, placeholder) = decode_textarea_spec(raw_label);
    let font_size = node.modifiers.font_size.unwrap_or(spec_fs).max(8.0);
    let line_h = crate::measure::resolve_line_height(font_size, node.modifiers.line_height);
    let (font_style, weight) = resolve_font_style(
        node.modifiers.font_family.as_deref(),
        node.modifiers.font_weight,
    );
    let accent = to_rgba(theme.accent);
    let bg = explicit_bg.unwrap_or_else(|| to_rgba(theme.surface));
    dl.push(DrawCommand::RoundedRect { rect, radius, color: bg });
    let (bw, bcol) = match node.modifiers.border {
        Some((w, [r, g, b, a])) => (w, ColorRgba { r, g, b, a }),
        None if focused => (2.0, accent),
        None => (1.0, with_alpha(text_col, 0.25)),
    };
    if bw > 0.0 && bcol.a > 0.0 {
        dl.push(DrawCommand::RoundedBorder { rect, radius, width: bw, color: bcol });
    }

    let pad_x = 10.0;
    let pad_y = 8.0;
    let inner = Rect::new(
        rect.x + pad_x,
        rect.y + pad_y,
        (rect.width - pad_x * 2.0).max(1.0),
        (rect.height - pad_y * 2.0).max(1.0),
    );
    dl.push(DrawCommand::PushClip { rect: inner });

    let raw_text = text_state.map_or("", |s| s.text.as_str());
    let preedit = text_state
        .and_then(|s| s.ime_preedit.as_deref())
        .filter(|p| !p.is_empty());

    if raw_text.is_empty() && preedit.is_none() {
        if !placeholder.is_empty() {
            dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(inner.x, inner.y, inner.width, line_h),
                text: placeholder.to_owned(),
                font_size,
                style: weight,
                align: TextAlign::Start,
                color: with_alpha(text_col, 0.55),
            });
        }
        if focused {
            dl.push(DrawCommand::FillRect {
                rect: Rect::new(inner.x, inner.y + 2.0, 1.5, (line_h - 4.0).max(10.0)),
                color: accent,
            });
        }
        dl.push(DrawCommand::PopClip);
        return;
    }

    let mut composed_text = raw_text.to_owned();
    let cursor = text_state.map_or(0, |s| s.cursor.min(s.text.len()));
    if let Some(pre) = preedit {
        if composed_text.is_char_boundary(cursor) {
            composed_text.insert_str(cursor, pre);
        }
    }

    let lines = wrap_text_lines(
        &composed_text,
        WrapOptions {
            max_width: inner.width,
            font_size,
            style: font_style,
            max_lines,
            ellipsis: false,
        },
        text_engine.as_deref_mut(),
    );

    // Compute caret visual row/x so long prompts stay scrolled onto the caret.
    let prefix_end = cursor + preedit.map_or(0, str::len);
    let prefix = composed_text
        .get(..prefix_end.min(composed_text.len()))
        .unwrap_or(&composed_text);
    let prefix_lines = wrap_text_lines(
        prefix,
        WrapOptions {
            max_width: inner.width,
            font_size,
            style: font_style,
            max_lines,
            ellipsis: false,
        },
        text_engine.as_deref_mut(),
    );
    let caret_row = prefix_lines.len().saturating_sub(1);
    let caret_x = prefix_lines
        .last()
        .map_or(0.0, |l| measure_label_width(l, font_style, font_size, text_engine.as_deref_mut()));
    let caret_bottom = (caret_row + 1) as f32 * line_h;
    let scroll_y = (caret_bottom - inner.height).max(0.0);

    // Highlight selected line range when a selection is active.
    let has_sel = text_state.and_then(EditableTextState::selected_range).is_some();
    for (idx, line) in lines.iter().enumerate() {
        let ly = inner.y + idx as f32 * line_h - scroll_y;
        if ly + line_h < inner.y {
            continue;
        }
        if ly > inner.y + inner.height {
            break;
        }
        if has_sel && !line.is_empty() {
            let lw = measure_label_width(line, font_style, font_size, text_engine.as_deref_mut());
            dl.push(DrawCommand::FillRect {
                rect: Rect::new(inner.x, ly + 1.0, lw.min(inner.width), (line_h - 2.0).max(8.0)),
                color: with_alpha(accent, 0.25),
            });
        }
        if !line.is_empty() {
            dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(inner.x, ly, inner.width, line_h),
                text: line.clone(),
                font_size,
                style: weight,
                align: TextAlign::Start,
                color: text_col,
            });
        }
    }

    if let Some(pre) = preedit {
        let pre_w = measure_label_width(pre, font_style, font_size, text_engine);
        let uy = inner.y + caret_row as f32 * line_h - scroll_y + line_h - 2.0;
        let ux = (inner.x + caret_x - pre_w).max(inner.x);
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(ux, uy, pre_w.max(2.0), 1.5),
            color: accent,
        });
    }

    if focused {
        let cy = inner.y + caret_row as f32 * line_h - scroll_y + 2.0;
        let cx = (inner.x + caret_x).min(inner.x + inner.width - 1.5);
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(cx, cy, 1.5, (line_h - 4.0).max(10.0)),
            color: accent,
        });
    }
    dl.push(DrawCommand::PopClip);
}
