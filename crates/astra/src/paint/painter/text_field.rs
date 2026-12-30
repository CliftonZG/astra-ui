//! Single-line `TextField` painter with BiDi selection, caret geometry, and IME preedit underline.

use super::{to_rgba, with_alpha};
use crate::measure::measure_label_width;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_style_layout::ThemeTokens;
use astra_text::bidi_caret::{visual_caret_x, visual_selection_spans};
use astra_text::{FontStyle, TextEngine};
use astra_widgets::{EditableTextState, ViewNode};

pub(super) struct TextFieldPaintCtx<'a> {
    pub node: &'a ViewNode,
    pub rect: Rect,
    pub radius: f32,
    pub label: &'a str,
    pub font_size: f32,
    pub font_style: FontStyle,
    pub weight: TextWeightStyle,
    pub text_col: ColorRgba,
    pub explicit_bg: Option<ColorRgba>,
    pub focused: bool,
    pub is_rtl: bool,
    pub theme: &'a ThemeTokens,
    pub text_state: Option<&'a EditableTextState>,
    pub text_engine: Option<&'a mut TextEngine>,
}

pub(super) fn paint_text_field(ctx: TextFieldPaintCtx<'_>, dl: &mut DisplayList) {
    let TextFieldPaintCtx {
        node,
        rect,
        radius,
        label,
        font_size,
        font_style,
        weight,
        text_col,
        explicit_bg,
        focused,
        is_rtl: host_rtl,
        theme,
        text_state,
        mut text_engine,
    } = ctx;
    let field_radius = if radius > 0.0 {
        radius
    } else {
        theme.button_radius
    };
    let color = explicit_bg.unwrap_or_else(|| to_rgba(theme.surface));
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius: field_radius,
        color,
    });
    let (width, color) = match node.modifiers.border {
        // A visible explicit border still turns into the focus ring; a transparent one opts out.
        Some((width, [_, _, _, a])) if focused && a > 0.0 => {
            (width.max(1.5), to_rgba(theme.accent))
        }
        Some((width, [r, g, b, a])) => (width, ColorRgba { r, g, b, a }),
        None if focused => (1.5, to_rgba(theme.accent)),
        None => (1.0, with_alpha(text_col, 0.14)),
    };
    if width > 0.0 && color.a > 0.0 {
        dl.push(DrawCommand::RoundedBorder {
            rect,
            radius: field_radius,
            width,
            color,
        });
    }
    let inner = Rect::new(
        rect.x + 10.0,
        rect.y,
        (rect.width - 20.0).max(0.0),
        rect.height,
    );
    let (display_text, is_placeholder) = match text_state {
        Some(ed) if !ed.text.is_empty() || ed.ime_preedit.is_some() => {
            let mut s = ed.text.clone();
            if let Some(pre) = &ed.ime_preedit {
                let c = ed.cursor.min(s.len());
                s.insert_str(c, pre);
            }
            (s, false)
        }
        Some(_) | None => (label.to_owned(), true),
    };
    let has_strong_char = display_text
        .chars()
        .any(|ch| astra_text::bidi::is_rtl_char(ch) || ch.is_alphabetic());
    let base_dir = if let Some(explicit) =
        crate::reconcile::parse_dir_override(node.modifiers.layout_direction)
    {
        if explicit {
            astra_text::bidi::TextDirection::Rtl
        } else {
            astra_text::bidi::TextDirection::Ltr
        }
    } else if has_strong_char {
        astra_text::bidi::resolve_base_direction(&display_text)
    } else if host_rtl {
        astra_text::bidi::TextDirection::Rtl
    } else {
        astra_text::bidi::TextDirection::Ltr
    };
    let is_rtl = base_dir.is_rtl();
    let mixed_rtl = astra_text::bidi::has_rtl(&display_text);
    let text_align = if is_rtl {
        TextAlign::End
    } else {
        TextAlign::Start
    };
    let offset = match (text_state, text_engine.as_deref_mut()) {
        (Some(ed), Some(te)) => {
            crate::text_input::field_offset(ed, inner.width, font_size, font_style, te)
        }
        _ => 0.0,
    };
    dl.push(DrawCommand::PushClip { rect: inner });
    let inner = Rect::new(
        inner.x - offset,
        inner.y,
        inner.width + offset,
        inner.height,
    );
    if let Some(ed) = text_state {
        if let Some((start, end)) = ed.selected_range() {
            if mixed_rtl {
                if let Some(te) = text_engine.as_deref_mut() {
                    let total_w = te.measure_width(&ed.text, font_style, font_size);
                    let line_x = if is_rtl {
                        (inner.x + inner.width - total_w).max(inner.x)
                    } else {
                        inner.x
                    };
                    for (sx, sw) in visual_selection_spans(
                        &ed.text, start, end, base_dir, font_style, font_size, te,
                    ) {
                        dl.push(DrawCommand::FillRect {
                            rect: Rect::new(
                                line_x + sx,
                                rect.y + 7.0,
                                sw.max(2.0),
                                (rect.height - 14.0).max(12.0),
                            ),
                            color: with_alpha(to_rgba(theme.accent), 0.35),
                        });
                    }
                }
            } else {
                let x0 = measure_label_width(
                    &ed.text[..start],
                    font_style,
                    font_size,
                    text_engine.as_deref_mut(),
                );
                let x1 = measure_label_width(
                    &ed.text[..end],
                    font_style,
                    font_size,
                    text_engine.as_deref_mut(),
                );
                let sel_w = (x1 - x0).max(2.0).min((inner.width - x0).max(0.0));
                dl.push(DrawCommand::FillRect {
                    rect: Rect::new(
                        inner.x + x0,
                        rect.y + 7.0,
                        sel_w,
                        (rect.height - 14.0).max(12.0),
                    ),
                    color: with_alpha(to_rgba(theme.accent), 0.35),
                });
            }
        }
    }
    dl.push(DrawCommand::AlignedTextRun {
        rect: inner,
        text: display_text,
        font_size,
        style: weight,
        align: text_align,
        color: if is_placeholder {
            // Keep placeholder readable against dark tool-window surfaces.
            with_alpha(text_col, 0.58)
        } else {
            text_col
        },
    });
    // Draw underline beneath uncommitted IME preedit (e.g., Japanese/Chinese composition).
    if let Some(ed) = text_state {
        if let Some(pre) = &ed.ime_preedit {
            let c = ed.cursor.min(ed.text.len());
            let pre_x0 = measure_label_width(
                &ed.text[..c],
                font_style,
                font_size,
                text_engine.as_deref_mut(),
            );
            let pre_w = measure_label_width(pre, font_style, font_size, text_engine.as_deref_mut());
            let ux = if is_rtl {
                (inner.x + inner.width - pre_x0 - pre_w).max(inner.x)
            } else {
                inner.x + pre_x0
            };
            dl.push(DrawCommand::FillRect {
                rect: Rect::new(ux, rect.y + rect.height - 9.0, pre_w.max(2.0), 1.5),
                color: to_rgba(theme.accent),
            });
        }
    }
    dl.push(DrawCommand::PopClip);
    if focused {
        let cx = match text_state {
            Some(ed) => {
                let c = ed.cursor.min(ed.text.len());
                if mixed_rtl {
                    if let Some(te) = text_engine {
                        let total_w = te.measure_width(&ed.text, font_style, font_size);
                        let line_x = if is_rtl {
                            (inner.x + inner.width - total_w).max(inner.x)
                        } else {
                            inner.x
                        };
                        (line_x + visual_caret_x(&ed.text, c, base_dir, font_style, font_size, te))
                            .clamp(inner.x, inner.x + inner.width)
                    } else {
                        inner.x
                    }
                } else {
                    let cursor_x =
                        measure_label_width(&ed.text[..c], font_style, font_size, text_engine);
                    (inner.x + cursor_x).min(inner.x + inner.width)
                }
            }
            None => inner.x,
        };
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(cx, rect.y + 9.0, 1.5, (rect.height - 18.0).max(12.0)),
            color: to_rgba(theme.accent),
        });
    }
}
