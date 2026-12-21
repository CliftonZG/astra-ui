//! Real declarative widget `DisplayList` painting for [`crate::AstraApp`].
//!
//! Intrinsic layout measurement lives in [`crate::measure`].

pub use crate::measure::{measure_view_node, measure_view_node_with_engine};
use crate::measure::{
    measure_label_width, resolve_line_height, split_bool_suffix, split_checkbox_state,
};
use crate::rich_widgets::{decode_editor_spec, decode_image_spec, paint_text_editor, ImageFit};
use crate::scroll::{paint_scroll_chrome, ScrollSpec};
use crate::text_layout::{resolve_font_style, resolve_text_align, wrap_text_lines, WrapOptions};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_style_layout::{Color, ComputedStyle, ThemeTokens};
use astra_text::bidi_caret::{visual_caret_x, visual_selection_spans};
use astra_text::{FontStyle, TextEngine};
use astra_widgets::{ButtonStyle, EditableTextState, ScrollState2D, ViewNode};

fn to_rgba(c: Color) -> ColorRgba {
    ColorRgba { r: c.r, g: c.g, b: c.b, a: c.a }
}

fn with_alpha(c: ColorRgba, a: f32) -> ColorRgba {
    ColorRgba { r: c.r, g: c.g, b: c.b, a }
}

fn parse_unit_float(raw: &str, default: f32) -> f32 {
    raw.parse::<f32>().ok().map_or(default, |v| v.clamp(0.0, 1.0))
}

/// Per-node visual interaction state passed to [`paint_view_node`].
#[derive(Debug, Clone, Copy, Default)]
pub struct PaintFlags {
    pub hovered: bool,
    pub focused: bool,
}

/// Bundled context passed to [`paint_view_node`].
pub struct PaintContext<'a> {
    pub style: Option<&'a ComputedStyle>,
    pub theme: &'a ThemeTokens,
    pub flags: PaintFlags,
    pub text_state: Option<&'a EditableTextState>,
    pub scroll_state: Option<&'a ScrollState2D>,
    pub text_engine: Option<&'a mut TextEngine>,
}

/// Lowers a single [`ViewNode`] into real backend-agnostic [`DrawCommand`]s inside `rect`.
#[must_use]
pub fn paint_view_node(node: &ViewNode, rect: Rect, ctx: PaintContext<'_>) -> DisplayList {
    let PaintContext {
        style,
        theme,
        flags,
        text_state,
        scroll_state,
        mut text_engine,
    } = ctx;
    let mut dl = DisplayList::new();
    let radius = node
        .modifiers
        .corner_radius
        .or_else(|| style.map(|s| s.corner_radius))
        .unwrap_or(8.0);
    let font_size = node.modifiers.font_size.unwrap_or(14.0).max(8.0);
    let (font_style, weight) = resolve_font_style(
        node.modifiers.font_family.as_deref(),
        node.modifiers.font_weight.as_deref(),
    );
    let text_col = node
        .modifiers
        .foreground
        .map(|[r, g, b, a]| ColorRgba { r, g, b, a })
        .unwrap_or_else(|| to_rgba(theme.foreground));
    let explicit_bg = node.modifiers.background.map(|[r, g, b, a]| ColorRgba { r, g, b, a });
    let label = node.label.as_deref().unwrap_or("");

    match node.kind.as_str() {
        "Spacer" => {}
        "Divider" => {
            let y = rect.y + 0.5;
            dl.push(DrawCommand::Hairline { x0: rect.x, y0: y, x1: rect.x + rect.width, y1: y, color: text_col });
        }
        "VDivider" => {
            let x = rect.x + 0.5;
            dl.push(DrawCommand::Hairline { x0: x, y0: rect.y, x1: x, y1: rect.y + rect.height, color: text_col });
        }
        "Icon" => dl.push(DrawCommand::Icon { rect, name: label.to_owned(), color: text_col }),
        "Dot" => dl.push(DrawCommand::RoundedRect {
            rect,
            radius: rect.width.min(rect.height) * 0.5,
            color: explicit_bg.unwrap_or(text_col),
        }),
        "ScrollView" | "LazyColumn" | "LazyRow" => {
            if let Some(spec) = ScrollSpec::decode(label) {
                let default_state = ScrollState2D::new();
                let st = scroll_state.unwrap_or(&default_state);
                dl.push(DrawCommand::RoundedRect { rect, radius, color: with_alpha(to_rgba(theme.surface), 0.72) });
                dl.push(DrawCommand::RoundedBorder { rect, radius, width: 1.0, color: with_alpha(text_col, 0.14) });
                dl.push(DrawCommand::PushClip { rect });
                paint_scroll_chrome(rect, spec, st, theme, &mut dl);
                dl.push(DrawCommand::PopClip);
            }
        }
        "Image" => {
            if let Some((texture_id, src_w, src_h, fit)) = decode_image_spec(label) {
                let dst = fit.fit_rect(src_w, src_h, rect);
                let clip = matches!(fit, ImageFit::Cover);
                if clip {
                    dl.push(DrawCommand::PushClip { rect });
                }
                let tint = node.modifiers.foreground.map_or(
                    ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                    |[r, g, b, a]| ColorRgba { r, g, b, a },
                );
                dl.push(DrawCommand::RoundedImage { rect: dst, radius, texture_id, tint });
                if clip {
                    dl.push(DrawCommand::PopClip);
                }
            }
        }
        "TextEditor" => {
            let (_, _, placeholder) = decode_editor_spec(label);
            paint_text_editor(rect, placeholder, text_state, flags.focused, theme, &mut dl);
        }
        "Container" | "Box" | "VStack" | "HStack" | "ZStack" | "Grid" => {
            let bg = explicit_bg.or_else(|| style.filter(|s| s.background.a > 0.0).map(|s| to_rgba(s.background)));
            if let Some(color) = bg {
                dl.push(DrawCommand::RoundedRect { rect, radius, color });
            }
            if let Some((bw, [r, g, b, a])) = node.modifiers.border {
                if bw > 0.0 && a > 0.0 {
                    dl.push(DrawCommand::RoundedBorder {
                        rect,
                        radius,
                        width: bw,
                        color: ColorRgba { r, g, b, a },
                    });
                }
            }
        }
        "Text" => {
            let pad = crate::reconcile::node_padding(node);
            let inner = Rect::new(
                rect.x + pad.left,
                rect.y + pad.top,
                (rect.width - pad.left - pad.right).max(0.0),
                (rect.height - pad.top - pad.bottom).max(0.0),
            );
            let fallback_align = if let Some(color) = explicit_bg {
                dl.push(DrawCommand::RoundedRect { rect, radius, color });
                TextAlign::Center
            } else {
                TextAlign::Start
            };
            let align = resolve_text_align(node.modifiers.text_align.as_deref(), fallback_align);
            let multiline = node.modifiers.wrap == Some(true)
                || label.contains('\n')
                || node.modifiers.max_lines.is_some()
                || node.modifiers.ellipsis;
            if multiline {
                let max_width = if node.modifiers.wrap == Some(false) { f32::INFINITY } else { inner.width.max(1.0) };
                let lines = wrap_text_lines(
                    label,
                    WrapOptions { max_width, font_size, style: font_style, max_lines: node.modifiers.max_lines, ellipsis: node.modifiers.ellipsis },
                    text_engine,
                );
                let lh = resolve_line_height(font_size, node.modifiers.line_height);
                for (idx, line) in lines.into_iter().enumerate() {
                    dl.push(DrawCommand::AlignedTextRun {
                        rect: Rect::new(inner.x, inner.y + idx as f32 * lh, inner.width, lh),
                        text: line, font_size, style: weight, align, color: text_col,
                    });
                }
            } else {
                dl.push(DrawCommand::AlignedTextRun {
                    rect: inner, text: label.to_owned(), font_size, style: weight, align, color: text_col,
                });
            }
        }
        "Button" => {
            let preset = node.modifiers.button_style.unwrap_or(ButtonStyle::Secondary);
            let (bg, fg, border) = button_colors(preset, theme, flags.hovered);
            if bg.a > 0.0 {
                dl.push(DrawCommand::RoundedRect { rect, radius, color: bg });
            }
            if let Some(bc) = border {
                dl.push(DrawCommand::RoundedBorder { rect, radius, width: 1.0, color: bc });
            }
            dl.push(DrawCommand::AlignedTextRun {
                rect,
                text: label.to_owned(),
                font_size,
                style: TextWeightStyle::SansMedium,
                align: TextAlign::Center,
                color: fg,
            });
        }
        "Switch" => {
            let (clean_label, state_opt) = split_bool_suffix(label);
            let on = state_opt.unwrap_or(false);
            let track = Rect::new(rect.x, rect.y + (rect.height - 22.0) * 0.5, 42.0, 22.0);
            dl.push(DrawCommand::RoundedRect {
                rect: track,
                radius: 11.0,
                color: if on { to_rgba(theme.accent) } else { to_rgba(theme.surface) },
            });
            dl.push(DrawCommand::RoundedBorder {
                rect: track,
                radius: 11.0,
                width: 1.0,
                color: if on || flags.hovered {
                    to_rgba(theme.accent)
                } else {
                    with_alpha(text_col, 0.30)
                },
            });
            let knob_x = if on { track.x + 23.0 } else { track.x + 3.0 };
            let knob = Rect::new(knob_x, track.y + 3.0, 16.0, 16.0);
            dl.push(DrawCommand::RoundedRect {
                rect: knob,
                radius: 8.0,
                color: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            });
            if !clean_label.is_empty() {
                dl.push(DrawCommand::AlignedTextRun {
                    rect: Rect::new(track.x + 52.0, rect.y, (rect.width - 52.0).max(0.0), rect.height),
                    text: clean_label.to_owned(),
                    font_size,
                    style: TextWeightStyle::Sans,
                    align: TextAlign::Start,
                    color: text_col,
                });
            }
        }
        "Checkbox" => {
            let (clean_label, checked, indeterminate) = split_checkbox_state(label);
            let box_r = Rect::new(rect.x, rect.y + (rect.height - 18.0) * 0.5, 18.0, 18.0);
            let filled = checked || indeterminate;
            dl.push(DrawCommand::RoundedRect {
                rect: box_r,
                radius: 4.0,
                color: if filled { to_rgba(theme.accent) } else { to_rgba(theme.surface) },
            });
            dl.push(DrawCommand::RoundedBorder {
                rect: box_r,
                radius: 4.0,
                width: 1.0,
                color: if filled || flags.hovered || flags.focused {
                    to_rgba(theme.accent)
                } else {
                    with_alpha(text_col, 0.35)
                },
            });
            if checked {
                dl.push(DrawCommand::Icon {
                    rect: Rect::new(box_r.x + 2.5, box_r.y + 2.5, 13.0, 13.0),
                    name: "check".into(),
                    color: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                });
            } else if indeterminate {
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(box_r.x + 4.0, box_r.y + 8.0, 10.0, 2.0),
                    radius: 1.0,
                    color: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                });
            }
            if !clean_label.is_empty() {
                dl.push(DrawCommand::AlignedTextRun {
                    rect: Rect::new(box_r.x + 26.0, rect.y, (rect.width - 26.0).max(0.0), rect.height),
                    text: clean_label.to_owned(),
                    font_size,
                    style: TextWeightStyle::Sans,
                    align: TextAlign::Start,
                    color: text_col,
                });
            }
        }
        "Slider" => {
            let value = parse_unit_float(label, 0.5);
            let pad_x = 8.0;
            let track_w = (rect.width - pad_x * 2.0).max(1.0);
            let track = Rect::new(rect.x + pad_x, rect.y + (rect.height - 4.0) * 0.5, track_w, 4.0);
            dl.push(DrawCommand::RoundedRect { rect: track, radius: 2.0, color: to_rgba(theme.surface) });
            let fill_w = (track.width * value).max(0.0);
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(track.x, track.y, fill_w, 4.0), radius: 2.0, color: to_rgba(theme.accent) });
            let knob_r = if flags.hovered || flags.focused { 9.0 } else { 8.0 };
            let knob_cx = track.x + fill_w;
            let knob_cy = rect.y + rect.height * 0.5;
            if flags.hovered || flags.focused {
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(knob_cx - 12.0, knob_cy - 12.0, 24.0, 24.0),
                    radius: 12.0,
                    color: with_alpha(to_rgba(theme.accent), 0.22),
                });
            }
            dl.push(DrawCommand::RoundedRect {
                rect: Rect::new(knob_cx - knob_r, knob_cy - knob_r, knob_r * 2.0, knob_r * 2.0),
                radius: knob_r,
                color: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            });
            dl.push(DrawCommand::RoundedBorder {
                rect: Rect::new(knob_cx - knob_r, knob_cy - knob_r, knob_r * 2.0, knob_r * 2.0),
                radius: knob_r,
                width: 1.5,
                color: to_rgba(theme.accent),
            });
        }
        "ProgressBar" => {
            let progress = parse_unit_float(label, 0.0);
            let track = Rect::new(rect.x, rect.y + (rect.height - 6.0) * 0.5, rect.width, 6.0);
            dl.push(DrawCommand::RoundedRect { rect: track, radius: 3.0, color: to_rgba(theme.surface) });
            dl.push(DrawCommand::RoundedRect {
                rect: Rect::new(track.x, track.y, (track.width * progress).max(0.0), 6.0),
                radius: 3.0,
                color: to_rgba(theme.accent),
            });
        }
        "TextField" => {
            dl.push(DrawCommand::RoundedRect { rect, radius, color: to_rgba(theme.surface) });
            dl.push(DrawCommand::RoundedBorder {
                rect,
                radius,
                width: if flags.focused { 1.5 } else { 1.0 },
                color: if flags.focused { to_rgba(theme.accent) } else { with_alpha(text_col, 0.25) },
            });
            let inner = Rect::new(rect.x + 10.0, rect.y, (rect.width - 20.0).max(0.0), rect.height);
            let (display_text, is_placeholder) = match text_state {
                Some(ed) if !ed.text.is_empty() || ed.ime_preedit.is_some() => {
                    let mut s = ed.text.clone();
                    if let Some(pre) = &ed.ime_preedit {
                        let c = ed.cursor.min(s.len());
                        s.insert_str(c, pre);
                    }
                    (s, false)
                }
                Some(_) => (label.to_owned(), true),
                None => (label.to_owned(), true),
            };
            let base_dir = astra_text::bidi::resolve_base_direction(&display_text);
            let is_rtl = base_dir.is_rtl();
            let mixed_rtl = astra_text::bidi::has_rtl(&display_text);
            let text_align = if is_rtl { TextAlign::End } else { TextAlign::Start };
            if let Some(ed) = text_state {
                if let Some((start, end)) = ed.selected_range() {
                    if mixed_rtl {
                        if let Some(te) = text_engine.as_deref_mut() {
                            let total_w = te.measure_width(&ed.text, FontStyle::Sans, font_size);
                            let line_x = if is_rtl { (inner.x + inner.width - total_w).max(inner.x) } else { inner.x };
                            for (sx, sw) in visual_selection_spans(&ed.text, start, end, base_dir, FontStyle::Sans, font_size, te) {
                                dl.push(DrawCommand::FillRect {
                                    rect: Rect::new(line_x + sx, rect.y + 7.0, sw.max(2.0), (rect.height - 14.0).max(12.0)),
                                    color: with_alpha(to_rgba(theme.accent), 0.35),
                                });
                            }
                        }
                    } else {
                        let x0 = measure_label_width(&ed.text[..start], FontStyle::Sans, font_size, text_engine.as_deref_mut());
                        let x1 = measure_label_width(&ed.text[..end], FontStyle::Sans, font_size, text_engine.as_deref_mut());
                        let sel_w = (x1 - x0).max(2.0).min((inner.width - x0).max(0.0));
                        dl.push(DrawCommand::FillRect {
                            rect: Rect::new(inner.x + x0, rect.y + 7.0, sel_w, (rect.height - 14.0).max(12.0)),
                            color: with_alpha(to_rgba(theme.accent), 0.35),
                        });
                    }
                }
            }
            dl.push(DrawCommand::PushClip { rect: inner });
            dl.push(DrawCommand::AlignedTextRun {
                rect: inner,
                text: display_text,
                font_size,
                style: TextWeightStyle::Sans,
                align: text_align,
                color: if is_placeholder { with_alpha(text_col, 0.45) } else { text_col },
            });
            // Draw underline beneath uncommitted IME preedit (e.g., Japanese/Chinese composition).
            if let Some(ed) = text_state {
                if let Some(pre) = &ed.ime_preedit {
                    let c = ed.cursor.min(ed.text.len());
                    let pre_x0 = measure_label_width(&ed.text[..c], FontStyle::Sans, font_size, text_engine.as_deref_mut());
                    let pre_w = measure_label_width(pre, FontStyle::Sans, font_size, text_engine.as_deref_mut());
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
            if flags.focused {
                let cx = match text_state {
                    Some(ed) => {
                        let c = ed.cursor.min(ed.text.len());
                        if mixed_rtl {
                            if let Some(te) = text_engine {
                                let total_w = te.measure_width(&ed.text, FontStyle::Sans, font_size);
                                let line_x = if is_rtl { (inner.x + inner.width - total_w).max(inner.x) } else { inner.x };
                                (line_x + visual_caret_x(&ed.text, c, base_dir, FontStyle::Sans, font_size, te))
                                    .clamp(inner.x, inner.x + inner.width)
                            } else {
                                inner.x
                            }
                        } else {
                            let cursor_x = measure_label_width(&ed.text[..c], FontStyle::Sans, font_size, text_engine);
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
        _ => {
            let bg = style.map_or(to_rgba(theme.surface), |s| to_rgba(s.background));
            dl.push(DrawCommand::RoundedRect { rect, radius, color: bg });
        }
    }
    dl
}

fn button_colors(
    preset: ButtonStyle,
    theme: &ThemeTokens,
    hovered: bool,
) -> (ColorRgba, ColorRgba, Option<ColorRgba>) {
    let primary = to_rgba(theme.accent);
    let fg = to_rgba(theme.foreground);
    let surface = to_rgba(theme.surface);
    match preset {
        ButtonStyle::Primary => {
            let bg = if hovered {
                ColorRgba { r: (primary.r + 0.08).min(1.0), g: (primary.g + 0.08).min(1.0), b: (primary.b + 0.08).min(1.0), a: primary.a }
            } else {
                primary
            };
            (bg, ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)
        }
        ButtonStyle::Secondary => (
            if hovered { with_alpha(primary, 0.22) } else { surface },
            fg,
            Some(if hovered { primary } else { with_alpha(fg, 0.20) }),
        ),
        ButtonStyle::Ghost => (
            if hovered { with_alpha(fg, 0.10) } else { ColorRgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 } },
            fg,
            None,
        ),
        ButtonStyle::Destructive => (
            ColorRgba { r: 0.86, g: 0.24, b: 0.24, a: if hovered { 0.92 } else { 1.0 } },
            ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            None,
        ),
    }
}
