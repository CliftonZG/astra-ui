//! Real declarative widget measurement and `DisplayList` painting for [`crate::AstraApp`].

use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_style_layout::{Color, ComputedStyle, ThemeTokens};
use astra_widgets::{ButtonStyle, ViewNode};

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

fn estimate_text_width(label: &str, font_size: f32) -> f32 {
    label.chars().count() as f32 * font_size * 0.56
}

/// Computes realistic intrinsic `(width, height)` for a [`ViewNode`] from its kind, label,
/// font size, and padding instead of hardcoded constants.
#[must_use]
pub fn measure_view_node(node: &ViewNode) -> (f32, f32) {
    let font_size = node.modifiers.font_size.unwrap_or(14.0).max(8.0);
    let pad = node.modifiers.padding.unwrap_or(0.0).max(0.0);
    let label = node.label.as_deref().unwrap_or("");
    let text_w = estimate_text_width(label, font_size);
    let line_h = font_size * 1.4;

    let (w, h) = match node.kind.as_str() {
        "Text" => (text_w.max(24.0), line_h),
        "Button" => ((text_w + 32.0).max(72.0), (line_h + 18.0).max(36.0)),
        "Switch" => ((text_w + 56.0).max(52.0), 28.0),
        "Checkbox" => ((text_w + 30.0).max(28.0), 24.0),
        "Slider" => (180.0, 24.0),
        "ProgressBar" => (180.0, 12.0),
        "TextField" => (220.0, 38.0),
        _ => (0.0, 0.0),
    };
    (w + pad * 2.0, h + pad * 2.0)
}

/// Per-node visual interaction state passed to [`paint_view_node`].
#[derive(Debug, Clone, Copy, Default)]
pub struct PaintFlags {
    pub hovered: bool,
    pub focused: bool,
}

/// Lowers a single [`ViewNode`] into real backend-agnostic [`DrawCommand`]s inside `rect`.
#[must_use]
pub fn paint_view_node(
    node: &ViewNode,
    rect: Rect,
    style: Option<&ComputedStyle>,
    theme: &ThemeTokens,
    flags: PaintFlags,
) -> DisplayList {
    let mut dl = DisplayList::new();
    let radius = node
        .modifiers
        .corner_radius
        .or_else(|| style.map(|s| s.corner_radius))
        .unwrap_or(8.0);
    let font_size = node.modifiers.font_size.unwrap_or(14.0).max(8.0);
    let weight = text_weight_from_modifier(node.modifiers.font_weight.as_deref());
    let text_col = to_rgba(theme.foreground);
    let label = node.label.as_deref().unwrap_or("");

    match node.kind.as_str() {
        "VStack" | "HStack" | "ZStack" => {
            if let Some(s) = style {
                if s.background.a > 0.0 {
                    dl.push(DrawCommand::RoundedRect {
                        rect,
                        radius,
                        color: to_rgba(s.background),
                    });
                }
            }
        }
        "Text" => {
            dl.push(DrawCommand::AlignedTextRun {
                rect,
                text: label.to_owned(),
                font_size,
                style: weight,
                align: TextAlign::Start,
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
            let track = Rect::new(rect.x, rect.y + (rect.height - 22.0) * 0.5, 42.0, 22.0);
            let active = flags.focused || flags.hovered;
            dl.push(DrawCommand::RoundedRect {
                rect: track,
                radius: 11.0,
                color: if active { to_rgba(theme.accent) } else { to_rgba(theme.surface) },
            });
            let knob = Rect::new(track.x + 22.0, track.y + 3.0, 16.0, 16.0);
            dl.push(DrawCommand::RoundedRect {
                rect: knob,
                radius: 8.0,
                color: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            });
            if !label.is_empty() {
                dl.push(DrawCommand::AlignedTextRun {
                    rect: Rect::new(track.x + 50.0, rect.y, (rect.width - 50.0).max(0.0), rect.height),
                    text: label.to_owned(),
                    font_size,
                    style: TextWeightStyle::Sans,
                    align: TextAlign::Start,
                    color: text_col,
                });
            }
        }
        "Checkbox" => {
            let box_r = Rect::new(rect.x, rect.y + (rect.height - 18.0) * 0.5, 18.0, 18.0);
            dl.push(DrawCommand::RoundedRect {
                rect: box_r,
                radius: 4.0,
                color: to_rgba(theme.surface),
            });
            dl.push(DrawCommand::RoundedBorder {
                rect: box_r,
                radius: 4.0,
                width: 1.0,
                color: if flags.hovered || flags.focused {
                    to_rgba(theme.accent)
                } else {
                    with_alpha(text_col, 0.35)
                },
            });
            if !label.is_empty() {
                dl.push(DrawCommand::AlignedTextRun {
                    rect: Rect::new(box_r.x + 26.0, rect.y, (rect.width - 26.0).max(0.0), rect.height),
                    text: label.to_owned(),
                    font_size,
                    style: TextWeightStyle::Sans,
                    align: TextAlign::Start,
                    color: text_col,
                });
            }
        }
        "Slider" => {
            let track = Rect::new(rect.x, rect.y + (rect.height - 4.0) * 0.5, rect.width, 4.0);
            dl.push(DrawCommand::RoundedRect { rect: track, radius: 2.0, color: to_rgba(theme.surface) });
            let fill = Rect::new(track.x, track.y, track.width * 0.5, 4.0);
            dl.push(DrawCommand::RoundedRect { rect: fill, radius: 2.0, color: to_rgba(theme.accent) });
            let knob = Rect::new(track.x + fill.width - 8.0, rect.y + (rect.height - 16.0) * 0.5, 16.0, 16.0);
            dl.push(DrawCommand::RoundedRect { rect: knob, radius: 8.0, color: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 } });
        }
        "ProgressBar" => {
            let track = Rect::new(rect.x, rect.y + (rect.height - 6.0) * 0.5, rect.width, 6.0);
            dl.push(DrawCommand::RoundedRect { rect: track, radius: 3.0, color: to_rgba(theme.surface) });
            let fill = Rect::new(track.x, track.y, track.width * 0.65, 6.0);
            dl.push(DrawCommand::RoundedRect { rect: fill, radius: 3.0, color: to_rgba(theme.accent) });
        }
        "TextField" => {
            dl.push(DrawCommand::RoundedRect { rect, radius, color: to_rgba(theme.surface) });
            dl.push(DrawCommand::RoundedBorder {
                rect,
                radius,
                width: if flags.focused { 1.5 } else { 1.0 },
                color: if flags.focused { to_rgba(theme.accent) } else { with_alpha(text_col, 0.25) },
            });
            dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(rect.x + 10.0, rect.y, (rect.width - 20.0).max(0.0), rect.height),
                text: label.to_owned(),
                font_size,
                style: TextWeightStyle::Sans,
                align: TextAlign::Start,
                color: with_alpha(text_col, 0.85),
            });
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
