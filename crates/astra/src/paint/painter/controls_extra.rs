//! Split divider, badge, chip, and segmented-control painters extracted from [`super::controls`].

use super::{blend, to_rgba, with_alpha};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_style_layout::ThemeTokens;

/// Draws the visible split divider centered inside the (wider) handle `rect`.
pub(super) fn paint_split_divider(rect: Rect, label: &str, color: ColorRgba, dl: &mut DisplayList) {
    let mut fields = label.split(':');
    let axis = fields.next().unwrap_or(label);
    let thickness = fields
        .next()
        .and_then(|t| t.parse::<f32>().ok())
        .unwrap_or(1.0)
        .max(0.0);
    if axis != "V" {
        let cx = rect.x + rect.width * 0.5;
        if thickness <= 1.0 {
            dl.push(DrawCommand::Hairline {
                x0: cx,
                y0: rect.y,
                x1: cx,
                y1: rect.y + rect.height,
                color,
            });
        } else {
            dl.push(DrawCommand::RoundedRect {
                rect: Rect::new(cx - thickness * 0.5, rect.y, thickness, rect.height),
                radius: 0.0,
                color,
            });
        }
    } else {
        let cy = rect.y + rect.height * 0.5;
        if thickness <= 1.0 {
            dl.push(DrawCommand::Hairline {
                x0: rect.x,
                y0: cy,
                x1: rect.x + rect.width,
                y1: cy,
                color,
            });
        } else {
            dl.push(DrawCommand::RoundedRect {
                rect: Rect::new(rect.x, cy - thickness * 0.5, rect.width, thickness),
                radius: 0.0,
                color,
            });
        }
    }
}

/// Paints a pill or dot [`astra_widgets::Badge`].
pub(super) fn paint_badge(
    rect: Rect,
    label: &str,
    font_size: f32,
    explicit_bg: Option<ColorRgba>,
    text_col: ColorRgba,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let fill = explicit_bg.unwrap_or_else(|| to_rgba(theme.accent));
    let r = (rect.width.min(rect.height) * 0.5).max(0.0);
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius: r,
        color: fill,
    });
    if !label.is_empty() {
        dl.push(DrawCommand::AlignedTextRun {
            rect,
            text: label.to_owned(),
            font_size: font_size.clamp(9.0, 13.0),
            style: TextWeightStyle::SansBold,
            align: TextAlign::Center,
            color: if explicit_bg.is_some() {
                text_col
            } else {
                ColorRgba {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                }
            },
        });
    }
}

/// Paints a rounded pill [`astra_widgets::Chip`] with selected, hover, and border states.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_chip(
    rect: Rect,
    label: &str,
    font_size: f32,
    explicit_bg: Option<ColorRgba>,
    text_col: ColorRgba,
    selected: bool,
    hovered: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let base = if selected {
        with_alpha(to_rgba(theme.accent), 0.18)
    } else {
        explicit_bg.unwrap_or_else(|| blend(to_rgba(theme.surface), text_col, 0.08))
    };
    let fill = if hovered {
        blend(base, to_rgba(theme.accent), 0.14)
    } else {
        base
    };
    let r = (rect.height * 0.5).max(4.0);
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius: r,
        color: fill,
    });
    dl.push(DrawCommand::RoundedBorder {
        rect,
        radius: r,
        width: 1.0,
        color: if selected || hovered {
            to_rgba(theme.accent)
        } else {
            with_alpha(text_col, 0.24)
        },
    });
    if !label.is_empty() {
        dl.push(DrawCommand::AlignedTextRun {
            rect,
            text: label.to_owned(),
            font_size: font_size.clamp(9.5, 14.0),
            style: if selected {
                TextWeightStyle::SansBold
            } else {
                TextWeightStyle::Sans
            },
            align: TextAlign::Center,
            color: if selected {
                to_rgba(theme.accent)
            } else {
                text_col
            },
        });
    }
}

/// Paints a rounded track with all segments and an elevated active pill for
/// [`astra_widgets::SegmentedControl`].
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_segmented_control(
    rect: Rect,
    label: &str,
    font_size: f32,
    text_col: ColorRgba,
    hovered: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let r = 6.0;
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius: r,
        color: blend(to_rgba(theme.surface), text_col, 0.08),
    });
    dl.push(DrawCommand::RoundedBorder {
        rect,
        radius: r,
        width: 1.0,
        color: with_alpha(text_col, 0.20),
    });
    let Some(astra_widgets::ControlState::Segmented(seg_state)) =
        astra_widgets::ControlState::from_node_parts("SegmentedControl", label, None)
    else {
        return;
    };
    let (selected, segments) = (seg_state.selected_index, seg_state.segments);
    if segments.is_empty() {
        return;
    }
    let inner_x = rect.x + 2.0;
    let inner_y = rect.y + 2.0;
    let inner_w = (rect.width - 4.0).max(0.0);
    let inner_h = (rect.height - 4.0).max(0.0);
    let seg_w = inner_w / segments.len() as f32;
    let font_sz = font_size.clamp(10.0, 14.0);
    for (idx, seg) in segments.iter().enumerate() {
        let sx = inner_x + idx as f32 * seg_w;
        let seg_rect = Rect::new(sx, inner_y, seg_w, inner_h);
        let is_selected = idx == selected;
        if is_selected {
            dl.push(DrawCommand::RoundedRect {
                rect: seg_rect,
                radius: (r - 2.0).max(2.0),
                color: if hovered {
                    blend(to_rgba(theme.surface), to_rgba(theme.accent), 0.16)
                } else {
                    to_rgba(theme.surface)
                },
            });
            dl.push(DrawCommand::RoundedBorder {
                rect: seg_rect,
                radius: (r - 2.0).max(2.0),
                width: 1.0,
                color: with_alpha(text_col, 0.18),
            });
        } else if idx > 0 && idx.saturating_sub(1) != selected {
            dl.push(DrawCommand::Hairline {
                x0: sx,
                y0: inner_y + 4.0,
                x1: sx,
                y1: inner_y + inner_h - 4.0,
                color: with_alpha(text_col, 0.14),
            });
        }
        dl.push(DrawCommand::AlignedTextRun {
            rect: seg_rect,
            text: (*seg).to_owned(),
            font_size: font_sz,
            style: if is_selected {
                TextWeightStyle::SansBold
            } else {
                TextWeightStyle::Sans
            },
            align: TextAlign::Center,
            color: if is_selected {
                text_col
            } else {
                with_alpha(text_col, 0.72)
            },
        });
    }
}
