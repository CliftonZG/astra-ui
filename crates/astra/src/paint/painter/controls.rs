//! Interactive form-control painting helpers (`Switch`, `Checkbox`, `Slider`, `ProgressBar`,
//! and `button_colors`) extracted from [`super`] to keep modules concise.

use super::{blend, parse_unit_float, to_rgba, with_alpha};
use crate::measure::{split_bool_suffix, split_checkbox_state};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_style_layout::ThemeTokens;
use astra_widgets::ButtonStyle;

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_switch(
    rect: Rect,
    label: &str,
    font_size: f32,
    text_col: ColorRgba,
    hovered: bool,
    is_rtl: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let (clean_label, state_opt) = split_bool_suffix(label);
    let on = state_opt.unwrap_or(false);
    let track_x = if is_rtl {
        rect.x + rect.width - 42.0
    } else {
        rect.x
    };
    let track = Rect::new(track_x, rect.y + (rect.height - 22.0) * 0.5, 42.0, 22.0);
    // Off-track must contrast with the surface it sits on. Using `theme.surface` made the track
    // vanish on a surface-colored card (a switch inside a settings card in light mode). Blend the
    // foreground into the surface so the off track reads as a filled, muted pill on any surface.
    let off_track = blend(to_rgba(theme.surface), text_col, 0.18);
    dl.push(DrawCommand::RoundedRect {
        rect: track,
        radius: 11.0,
        color: if on { to_rgba(theme.accent) } else { off_track },
    });
    dl.push(DrawCommand::RoundedBorder {
        rect: track,
        radius: 11.0,
        width: 1.0,
        color: if on || hovered {
            to_rgba(theme.accent)
        } else {
            with_alpha(text_col, 0.45)
        },
    });
    let knob_x = if on ^ is_rtl {
        track.x + 23.0
    } else {
        track.x + 3.0
    };
    dl.push(DrawCommand::RoundedRect {
        rect: Rect::new(knob_x, track.y + 3.0, 16.0, 16.0),
        radius: 8.0,
        color: ColorRgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        },
    });
    if !clean_label.is_empty() {
        let label_rect = if is_rtl {
            Rect::new(rect.x, rect.y, (rect.width - 52.0).max(0.0), rect.height)
        } else {
            Rect::new(
                track.x + 52.0,
                rect.y,
                (rect.width - 52.0).max(0.0),
                rect.height,
            )
        };
        dl.push(DrawCommand::AlignedTextRun {
            rect: label_rect,
            text: clean_label.to_owned(),
            font_size,
            style: TextWeightStyle::Sans,
            align: if is_rtl {
                TextAlign::End
            } else {
                TextAlign::Start
            },
            color: text_col,
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn paint_checkbox(
    rect: Rect,
    label: &str,
    font_size: f32,
    text_col: ColorRgba,
    highlighted: bool,
    is_rtl: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let (clean_label, checked, indeterminate) = split_checkbox_state(label);
    let box_x = if is_rtl {
        rect.x + rect.width - 18.0
    } else {
        rect.x
    };
    let box_r = Rect::new(box_x, rect.y + (rect.height - 18.0) * 0.5, 18.0, 18.0);
    let filled = checked || indeterminate;
    dl.push(DrawCommand::RoundedRect {
        rect: box_r,
        radius: 4.0,
        color: if filled {
            to_rgba(theme.accent)
        } else {
            to_rgba(theme.surface)
        },
    });
    dl.push(DrawCommand::RoundedBorder {
        rect: box_r,
        radius: 4.0,
        width: 1.0,
        color: if filled || highlighted {
            to_rgba(theme.accent)
        } else {
            with_alpha(text_col, 0.35)
        },
    });
    if checked {
        dl.push(DrawCommand::Icon {
            rect: Rect::new(box_r.x + 2.5, box_r.y + 2.5, 13.0, 13.0),
            name: "check".into(),
            color: ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        });
    } else if indeterminate {
        dl.push(DrawCommand::RoundedRect {
            rect: Rect::new(box_r.x + 4.0, box_r.y + 8.0, 10.0, 2.0),
            radius: 1.0,
            color: ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        });
    }
    if !clean_label.is_empty() {
        let label_rect = if is_rtl {
            Rect::new(rect.x, rect.y, (rect.width - 26.0).max(0.0), rect.height)
        } else {
            Rect::new(
                box_r.x + 26.0,
                rect.y,
                (rect.width - 26.0).max(0.0),
                rect.height,
            )
        };
        dl.push(DrawCommand::AlignedTextRun {
            rect: label_rect,
            text: clean_label.to_owned(),
            font_size,
            style: TextWeightStyle::Sans,
            align: if is_rtl {
                TextAlign::End
            } else {
                TextAlign::Start
            },
            color: text_col,
        });
    }
}

pub(super) fn paint_slider(
    rect: Rect,
    label: &str,
    active: bool,
    is_rtl: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let value = parse_unit_float(label, 0.5);
    let pad_x = 8.0;
    let track_w = (rect.width - pad_x * 2.0).max(1.0);
    let track = Rect::new(
        rect.x + pad_x,
        rect.y + (rect.height - 4.0) * 0.5,
        track_w,
        4.0,
    );
    dl.push(DrawCommand::RoundedRect {
        rect: track,
        radius: 2.0,
        color: to_rgba(theme.surface),
    });
    let fill_w = (track.width * value).max(0.0);
    let fill_x = if is_rtl {
        track.x + track.width - fill_w
    } else {
        track.x
    };
    dl.push(DrawCommand::RoundedRect {
        rect: Rect::new(fill_x, track.y, fill_w, 4.0),
        radius: 2.0,
        color: to_rgba(theme.accent),
    });
    let knob_r = if active { 9.0 } else { 8.0 };
    let knob_cx = if is_rtl { fill_x } else { track.x + fill_w };
    let knob_cy = rect.y + rect.height * 0.5;
    if active {
        dl.push(DrawCommand::RoundedRect {
            rect: Rect::new(knob_cx - 12.0, knob_cy - 12.0, 24.0, 24.0),
            radius: 12.0,
            color: with_alpha(to_rgba(theme.accent), 0.22),
        });
    }
    let knob_rect = Rect::new(
        knob_cx - knob_r,
        knob_cy - knob_r,
        knob_r * 2.0,
        knob_r * 2.0,
    );
    dl.push(DrawCommand::RoundedRect {
        rect: knob_rect,
        radius: knob_r,
        color: ColorRgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        },
    });
    dl.push(DrawCommand::RoundedBorder {
        rect: knob_rect,
        radius: knob_r,
        width: 1.5,
        color: to_rgba(theme.accent),
    });
}

pub(super) fn paint_progress_bar(
    rect: Rect,
    label: &str,
    is_rtl: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let is_indeterminate = label.trim().eq_ignore_ascii_case("indeterminate");
    let track = Rect::new(rect.x, rect.y + (rect.height - 6.0) * 0.5, rect.width, 6.0);
    dl.push(DrawCommand::RoundedRect {
        rect: track,
        radius: 3.0,
        color: to_rgba(theme.surface),
    });
    if is_indeterminate {
        let (phase, reduced) = super::paint_animation_phase();
        let bar_w = (track.width * 0.34).min(track.width).max(0.0);
        let travel = (track.width - bar_w).max(0.0);
        let frac = if reduced {
            0.5
        } else {
            let cyc = (phase * 0.85).fract();
            if is_rtl { 1.0 - cyc } else { cyc }
        };
        let fill_x = track.x + travel * frac;
        let mut color = to_rgba(theme.accent);
        if reduced {
            color.a *= 0.72;
        }
        dl.push(DrawCommand::RoundedRect {
            rect: Rect::new(fill_x, track.y, bar_w, 6.0),
            radius: 3.0,
            color,
        });
        return;
    }
    let progress = parse_unit_float(label, 0.0);
    let fill_w = (track.width * progress).max(0.0);
    let fill_x = if is_rtl {
        track.x + track.width - fill_w
    } else {
        track.x
    };
    dl.push(DrawCommand::RoundedRect {
        rect: Rect::new(fill_x, track.y, fill_w, 6.0),
        radius: 3.0,
        color: to_rgba(theme.accent),
    });
}

/// Paints a crisp 2px keyboard focus ring around interactive controls (`Button`, `Tab`, `DockTab`).
pub(super) fn paint_focus_ring(
    rect: Rect,
    radius: f32,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    if rect.is_empty() {
        return;
    }
    dl.push(DrawCommand::RoundedBorder {
        rect,
        radius,
        width: 2.0,
        color: to_rgba(theme.accent),
    });
}

pub(crate) fn button_colors(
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
                ColorRgba {
                    r: (primary.r + 0.08).min(1.0),
                    g: (primary.g + 0.08).min(1.0),
                    b: (primary.b + 0.08).min(1.0),
                    a: primary.a,
                }
            } else {
                primary
            };
            (
                bg,
                ColorRgba {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                },
                None,
            )
        }
        ButtonStyle::Secondary => (
            if hovered {
                with_alpha(primary, 0.22)
            } else {
                surface
            },
            fg,
            Some(if hovered {
                primary
            } else {
                with_alpha(fg, 0.20)
            }),
        ),
        ButtonStyle::Ghost => (
            if hovered {
                with_alpha(fg, 0.10)
            } else {
                ColorRgba {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                }
            },
            fg,
            None,
        ),
        ButtonStyle::Destructive => (
            ColorRgba {
                r: 0.86,
                g: 0.24,
                b: 0.24,
                a: if hovered { 0.92 } else { 1.0 },
            },
            ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            None,
        ),
    }
}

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
