//! Real declarative widget measurement and `DisplayList` painting for [`crate::AstraApp`].

use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_style_layout::{Color, ComputedStyle, ThemeTokens};
use astra_text::{FontStyle, TextEngine};
use astra_widgets::{ButtonStyle, EditableTextState, ScrollState2D, ViewNode};
use crate::scroll::{paint_scroll_chrome, ScrollSpec};

fn to_rgba(c: Color) -> ColorRgba {
    ColorRgba { r: c.r, g: c.g, b: c.b, a: c.a }
}

fn with_alpha(c: ColorRgba, a: f32) -> ColorRgba {
    ColorRgba { r: c.r, g: c.g, b: c.b, a }
}

fn text_weight_from_modifier(weight: Option<&str>) -> TextWeightStyle {
    match weight.map(|w| w.to_ascii_lowercase()).as_deref() {
        Some("bold") => TextWeightStyle::SansBold,
        Some("medium" | "semibold") => TextWeightStyle::SansMedium,
        _ => TextWeightStyle::Sans,
    }
}

fn font_style_from_weight(weight: TextWeightStyle) -> FontStyle {
    match weight {
        TextWeightStyle::SansBold => FontStyle::SansBold,
        TextWeightStyle::SansMedium => FontStyle::SansMedium,
        TextWeightStyle::Mono => FontStyle::Mono,
        TextWeightStyle::MonoBold => FontStyle::MonoBold,
        TextWeightStyle::MonoItalic => FontStyle::MonoItalic,
        TextWeightStyle::Sans => FontStyle::Sans,
    }
}

fn measure_label_width(label: &str, style: FontStyle, font_size: f32, engine: Option<&mut TextEngine>) -> f32 {
    if label.is_empty() {
        return 0.0;
    }
    match engine {
        Some(te) if te.has_fonts() => te.measure_width(label, style, font_size),
        _ => label.chars().count() as f32 * font_size * 0.56,
    }
}

fn split_bool_suffix(raw: &str) -> (&str, Option<bool>) {
    if let Some(prefix) = raw.strip_suffix(":true") {
        (prefix, Some(true))
    } else if let Some(prefix) = raw.strip_suffix(":false") {
        (prefix, Some(false))
    } else {
        match raw {
            "true" => ("", Some(true)),
            "false" => ("", Some(false)),
            _ => (raw, None),
        }
    }
}

fn split_checkbox_state(raw: &str) -> (&str, bool, bool) {
    if let Some(prefix) = raw.strip_suffix(":indeterminate") {
        (prefix, false, true)
    } else if let Some(prefix) = raw.strip_suffix(":true") {
        (prefix, true, false)
    } else if let Some(prefix) = raw.strip_suffix(":false") {
        (prefix, false, false)
    } else {
        (raw, false, false)
    }
}

fn parse_unit_float(raw: &str, default: f32) -> f32 {
    raw.parse::<f32>().ok().map_or(default, |v| v.clamp(0.0, 1.0))
}

/// Computes realistic intrinsic `(width, height)` for a [`ViewNode`] using real
/// [`TextEngine`] advance measurements when fonts are available.
#[must_use]
pub fn measure_view_node_with_engine(node: &ViewNode, text_engine: &mut TextEngine) -> (f32, f32) {
    measure_view_node_inner(node, Some(text_engine))
}

/// Computes realistic intrinsic `(width, height)` for a [`ViewNode`] using a heuristic fallback
/// when no [`TextEngine`] is available.
#[must_use]
pub fn measure_view_node(node: &ViewNode) -> (f32, f32) {
    measure_view_node_inner(node, None)
}

fn measure_view_node_inner(node: &ViewNode, text_engine: Option<&mut TextEngine>) -> (f32, f32) {
    let font_size = node.modifiers.font_size.unwrap_or(14.0).max(8.0);
    let pad = crate::reconcile::node_padding(node);
    let raw_label = node.label.as_deref().unwrap_or("");
    let display_label = match node.kind.as_str() {
        "Switch" => split_bool_suffix(raw_label).0,
        "Checkbox" => split_checkbox_state(raw_label).0,
        _ => raw_label,
    };
    let weight = text_weight_from_modifier(node.modifiers.font_weight.as_deref());
    let text_w = measure_label_width(display_label, font_style_from_weight(weight), font_size, text_engine);
    let line_h = font_size * 1.4;

    let (w, h) = match node.kind.as_str() {
        "Text" => (text_w.max(24.0), line_h),
        "Button" => ((text_w + 32.0).max(72.0), (line_h + 18.0).max(36.0)),
        "Switch" => ((text_w + 58.0).max(52.0), 28.0),
        "Checkbox" => ((text_w + 34.0).max(28.0), 24.0),
        "Slider" => (220.0, 24.0),
        "ProgressBar" => (220.0, 12.0),
        "TextField" => (260.0, 38.0),
        "Spacer" => (0.0, 0.0),
        "Divider" => (0.0, 1.0),
        "VDivider" => (1.0, 0.0),
        "Icon" | "Dot" => {
            let s = node.spacing.max(2.0);
            (s, s)
        }
        "ScrollView" | "LazyColumn" | "LazyRow" => {
            ScrollSpec::decode(raw_label).map_or((300.0, 200.0), |s| s.viewport_size())
        }
        _ => (0.0, 0.0),
    };
    (w + pad.left + pad.right, h + pad.top + pad.bottom)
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
    let weight = text_weight_from_modifier(node.modifiers.font_weight.as_deref());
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
            dl.push(DrawCommand::Hairline {
                x0: rect.x,
                y0: y,
                x1: rect.x + rect.width,
                y1: y,
                color: text_col,
            });
        }
        "VDivider" => {
            let x = rect.x + 0.5;
            dl.push(DrawCommand::Hairline {
                x0: x,
                y0: rect.y,
                x1: x,
                y1: rect.y + rect.height,
                color: text_col,
            });
        }
        "Icon" => {
            dl.push(DrawCommand::Icon {
                rect,
                name: label.to_owned(),
                color: text_col,
            });
        }
        "Dot" => {
            let r = rect.width.min(rect.height) * 0.5;
            dl.push(DrawCommand::RoundedRect {
                rect,
                radius: r,
                color: explicit_bg.unwrap_or(text_col),
            });
        }
        "ScrollView" | "LazyColumn" | "LazyRow" => {
            if let Some(spec) = ScrollSpec::decode(label) {
                let default_state = ScrollState2D::new();
                let st = scroll_state.unwrap_or(&default_state);
                dl.push(DrawCommand::RoundedRect {
                    rect,
                    radius,
                    color: with_alpha(to_rgba(theme.surface), 0.72),
                });
                dl.push(DrawCommand::RoundedBorder {
                    rect,
                    radius,
                    width: 1.0,
                    color: with_alpha(text_col, 0.14),
                });
                dl.push(DrawCommand::PushClip { rect });
                paint_scroll_chrome(rect, spec, st, theme, &mut dl);
                dl.push(DrawCommand::PopClip);
            }
        }
        "VStack" | "HStack" | "ZStack" => {
            let bg = explicit_bg.or_else(|| style.filter(|s| s.background.a > 0.0).map(|s| to_rgba(s.background)));
            if let Some(color) = bg {
                dl.push(DrawCommand::RoundedRect { rect, radius, color });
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
            let align = if let Some(color) = explicit_bg {
                dl.push(DrawCommand::RoundedRect { rect, radius, color });
                TextAlign::Center
            } else {
                TextAlign::Start
            };
            dl.push(DrawCommand::AlignedTextRun {
                rect: inner,
                text: label.to_owned(),
                font_size,
                style: weight,
                align,
                color: text_col,
            });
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
            if let Some(ed) = text_state {
                if let Some((start, end)) = ed.selected_range() {
                    let x0 = measure_label_width(&ed.text[..start], FontStyle::Sans, font_size, text_engine.as_deref_mut());
                    let x1 = measure_label_width(&ed.text[..end], FontStyle::Sans, font_size, text_engine.as_deref_mut());
                    let sel_w = (x1 - x0).max(2.0).min((inner.width - x0).max(0.0));
                    dl.push(DrawCommand::FillRect {
                        rect: Rect::new(inner.x + x0, rect.y + 7.0, sel_w, (rect.height - 14.0).max(12.0)),
                        color: with_alpha(to_rgba(theme.accent), 0.35),
                    });
                }
            }
            dl.push(DrawCommand::PushClip { rect: inner });
            dl.push(DrawCommand::AlignedTextRun {
                rect: inner,
                text: display_text,
                font_size,
                style: TextWeightStyle::Sans,
                align: TextAlign::Start,
                color: if is_placeholder { with_alpha(text_col, 0.45) } else { text_col },
            });
            dl.push(DrawCommand::PopClip);
            if flags.focused {
                let cursor_x = match text_state {
                    Some(ed) => {
                        let c = ed.cursor.min(ed.text.len());
                        measure_label_width(&ed.text[..c], FontStyle::Sans, font_size, text_engine)
                    }
                    None => 0.0,
                };
                let cx = (inner.x + cursor_x).min(inner.x + inner.width);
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
