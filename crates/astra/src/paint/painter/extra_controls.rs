//! Native `DisplayList` painting helpers for extended `astra-widgets` controls:
//! `RadioGroup`, `CircularProgress`, `DropdownSelect`, `Skeleton`, `DragValue`,
//! `RangeSlider`, `Knob`, `Spinbox`, and `TabRow`.

use super::{blend, parse_unit_float, to_rgba, with_alpha};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_style_layout::ThemeTokens;
use std::f32::consts::TAU;

/// Paints all options of a [`astra_widgets::RadioGroup`] with the active indicator filled.
pub(super) fn paint_radio_group(
    rect: Rect,
    label: &str,
    font_size: f32,
    text_col: ColorRgba,
    highlighted: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let Some(astra_widgets::ControlState::RadioGroup(rg)) =
        astra_widgets::ControlState::from_node_parts("RadioGroup", label, None)
    else {
        return;
    };
    let (selected, options) = (rg.selected_index, rg.options);
    if options.is_empty() {
        return;
    }
    let row_h = (rect.height / options.len() as f32).max(16.0);
    let r = 7.5;
    let cx = rect.x + r + 1.0;
    for (idx, opt) in options.iter().enumerate() {
        let ry = rect.y + idx as f32 * row_h;
        let cy = ry + row_h * 0.5;
        let is_selected = selected == Some(idx);
        dl.push(DrawCommand::Circle {
            center: (cx, cy),
            radius: r,
            fill: Some(to_rgba(theme.surface)),
            stroke: Some((
                1.5,
                if is_selected || highlighted {
                    to_rgba(theme.accent)
                } else {
                    with_alpha(text_col, 0.45)
                },
            )),
        });
        if is_selected {
            dl.push(DrawCommand::Circle {
                center: (cx, cy),
                radius: 3.75,
                fill: Some(to_rgba(theme.accent)),
                stroke: None,
            });
        }
        let text_r = Rect::new(
            cx + r + 8.0,
            ry,
            (rect.width - r * 2.0 - 10.0).max(0.0),
            row_h,
        );
        dl.push(DrawCommand::AlignedTextRun {
            rect: text_r,
            text: (*opt).to_owned(),
            font_size,
            style: TextWeightStyle::Sans,
            align: TextAlign::Start,
            color: text_col,
        });
    }
}

/// Paints a vector arc progress indicator for [`astra_widgets::CircularProgress`].
pub(super) fn paint_circular_progress(
    rect: Rect,
    label: &str,
    text_col: ColorRgba,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let radius = (rect.width.min(rect.height) * 0.5 - 3.0).max(4.0);
    let cx = rect.x + rect.width * 0.5;
    let cy = rect.y + rect.height * 0.5;
    let stroke = (radius * 0.22).clamp(2.0, 4.0);
    dl.push(DrawCommand::Circle {
        center: (cx, cy),
        radius,
        fill: None,
        stroke: Some((stroke, blend(to_rgba(theme.surface), text_col, 0.16))),
    });
    let is_indeterminate = label.trim().eq_ignore_ascii_case("indeterminate");
    let (phase, reduced) = super::paint_animation_phase();
    let (value, start_a) = if is_indeterminate {
        if reduced {
            (0.35, -std::f32::consts::FRAC_PI_2)
        } else {
            let spin = phase * TAU * 0.9;
            let breath = 0.24 + 0.36 * (0.5 - 0.5 * (phase * TAU * 0.45).cos());
            (breath, -std::f32::consts::FRAC_PI_2 + spin)
        }
    } else {
        (parse_unit_float(label, 0.35), -std::f32::consts::FRAC_PI_2)
    };
    let segments = ((value * 16.0).ceil() as usize).clamp(2, 16);
    let total_a = value.max(0.08) * TAU;
    for i in 0..segments {
        let a0 = start_a + (i as f32 / segments as f32) * total_a;
        let a1 = start_a + ((i + 1) as f32 / segments as f32) * total_a;
        dl.push(DrawCommand::Line {
            start: (cx + a0.cos() * radius, cy + a0.sin() * radius),
            end: (cx + a1.cos() * radius, cy + a1.sin() * radius),
            width: stroke,
            color: to_rgba(theme.accent),
        });
    }
}

/// Paints a rounded dropdown trigger with chevron for [`astra_widgets::DropdownSelect`].
/// Open popup menus are emitted later in [`compose_open_dropdown_overlays`] so they always
/// float above sibling nodes and escape parent `ScrollView` clips.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_dropdown_select(
    rect: Rect,
    label: &str,
    font_size: f32,
    text_col: ColorRgba,
    highlighted: bool,
    is_rtl: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let r = 6.0;
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius: r,
        color: to_rgba(theme.surface),
    });
    dl.push(DrawCommand::RoundedBorder {
        rect,
        radius: r,
        width: 1.0,
        color: if highlighted {
            to_rgba(theme.accent)
        } else {
            with_alpha(text_col, 0.28)
        },
    });
    let icon_sz = 12.0;
    let icon_x = if is_rtl {
        rect.x + 8.0
    } else {
        rect.x + rect.width - icon_sz - 8.0
    };
    let Some(astra_widgets::ControlState::Dropdown(dd)) =
        astra_widgets::ControlState::from_node_parts("DropdownSelect", label, None)
    else {
        return;
    };
    let shown = dd
        .selected_index
        .and_then(|i| dd.options.get(i))
        .map_or(dd.placeholder.as_str(), String::as_str);
    let (open, selected) = (dd.open, dd.selected_index);
    dl.push(DrawCommand::Icon {
        rect: Rect::new(icon_x, rect.y + (rect.height - icon_sz) * 0.5, icon_sz, icon_sz),
        name: if open {
            "chevron_up"
        } else {
            "chevron_down"
        }
        .into(),
        color: with_alpha(text_col, 0.72),
    });
    if !shown.is_empty() {
        let tx = if is_rtl {
            rect.x + icon_sz + 14.0
        } else {
            rect.x + 10.0
        };
        let tw = (rect.width - icon_sz - 24.0).max(0.0);
        dl.push(DrawCommand::AlignedTextRun {
            rect: Rect::new(tx, rect.y, tw, rect.height),
            text: shown.to_owned(),
            font_size,
            style: TextWeightStyle::Sans,
            align: if is_rtl {
                TextAlign::End
            } else {
                TextAlign::Start
            },
            color: if selected.is_some() {
                text_col
            } else {
                with_alpha(text_col, 0.65)
            },
        });
    }
}

/// Shared geometry helper returning `(menu_rect, flipped_above)` for an open `DropdownSelect`
/// popup, clamping horizontally inside `viewport` and flipping above `trigger` when near the
/// bottom edge. Used by both overlay painting and pointer hit-testing so pixels match clicks.
pub(crate) fn anchored_dropdown_popup_rect(
    trigger: Rect,
    viewport: Rect,
    option_count: usize,
) -> (Rect, bool) {
    let row_h = (trigger.height - 4.0).clamp(24.0, 30.0);
    let menu_h = option_count.min(8) as f32 * row_h + 8.0;
    let below_y = trigger.y + trigger.height + 4.0;
    let flipped = below_y + menu_h > viewport.y + viewport.height
        && trigger.y - 4.0 - menu_h >= viewport.y;
    let menu_y = if flipped {
        trigger.y - 4.0 - menu_h
    } else {
        below_y
    };
    let menu_x = trigger
        .x
        .clamp(viewport.x, (viewport.x + viewport.width - trigger.width).max(viewport.x));
    (Rect::new(menu_x, menu_y, trigger.width, menu_h), flipped)
}

/// Composes open [`astra_widgets::DropdownSelect`] popup menus in the top overlay pass so they
/// escape ancestor `ScrollView` clips, win z-order over siblings, and flip above the trigger
/// when near the bottom edge of `viewport`.
pub(crate) fn compose_open_dropdown_overlays(
    nodes: &crate::runtime::id_map::IdMap<astra_widgets::ViewNode>,
    rects: &crate::runtime::rect_map::RectMap,
    viewport: Rect,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let text_col = to_rgba(theme.foreground);
    for (id, node) in nodes.iter() {
        let Some(astra_widgets::ControlState::Dropdown(dd)) = node.typed_state() else {
            continue;
        };
        let Some(rect) = rects.get(id) else {
            continue;
        };
        let (open, selected, options) = (dd.open, dd.selected_index, dd.options);
        if !open || options.is_empty() {
            continue;
        }
        let r = 6.0;
        let row_h = (rect.height - 4.0).clamp(24.0, 30.0);
        let (menu, _) = anchored_dropdown_popup_rect(*rect, viewport, options.len());
        dl.push(DrawCommand::Shadow {
            rect: menu,
            radius: r,
            blur: 10.0,
            color: ColorRgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.28,
            },
        });
        dl.push(DrawCommand::RoundedRect {
            rect: menu,
            radius: r,
            color: to_rgba(theme.surface),
        });
        dl.push(DrawCommand::RoundedBorder {
            rect: menu,
            radius: r,
            width: 1.0,
            color: with_alpha(text_col, 0.22),
        });
        let font_size = node.modifiers.font_size.unwrap_or(13.0).max(9.0);
        for (idx, opt) in options.iter().take(8).enumerate() {
            let row = Rect::new(
                menu.x + 4.0,
                menu.y + 4.0 + idx as f32 * row_h,
                (menu.width - 8.0).max(0.0),
                row_h,
            );
            let is_sel = selected == Some(idx);
            if is_sel {
                dl.push(DrawCommand::RoundedRect {
                    rect: row,
                    radius: 4.0,
                    color: with_alpha(to_rgba(theme.accent), 0.16),
                });
                dl.push(DrawCommand::Icon {
                    rect: Rect::new(
                        row.x + row.width - 16.0,
                        row.y + (row.height - 10.0) * 0.5,
                        10.0,
                        10.0,
                    ),
                    name: "check".into(),
                    color: to_rgba(theme.accent),
                });
            }
            dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(row.x + 8.0, row.y, (row.width - 28.0).max(0.0), row.height),
                text: (*opt).to_owned(),
                font_size,
                style: if is_sel {
                    TextWeightStyle::SansBold
                } else {
                    TextWeightStyle::Sans
                },
                align: TextAlign::Start,
                color: if is_sel {
                    to_rgba(theme.accent)
                } else {
                    text_col
                },
            });
        }
    }
}

/// Paints a soft shimmer placeholder rectangle for [`astra_widgets::Skeleton`].
pub(super) fn paint_skeleton(
    rect: Rect,
    radius: f32,
    text_col: ColorRgba,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let (phase, reduced) = super::paint_animation_phase();
    let r = radius.max(4.0);
    let base = blend(to_rgba(theme.surface), text_col, 0.12);
    if reduced {
        let pulse = 0.14 + 0.04 * (phase * TAU * 0.3).sin().abs();
        let col = blend(to_rgba(theme.surface), text_col, pulse);
        dl.push(DrawCommand::RoundedRect {
            rect,
            radius: r,
            color: col,
        });
        return;
    }
    let hi = blend(to_rgba(theme.surface), text_col, 0.26);
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius: r,
        color: base,
    });
    let sweep = (phase * 0.75).fract();
    let band_w = (rect.width * 0.42).max(24.0);
    let band_x = rect.x - band_w + (rect.width + band_w * 2.0) * sweep;
    dl.push(DrawCommand::PushClip { rect });
    dl.push(DrawCommand::linear_gradient(
        Rect::new(band_x, rect.y, band_w, rect.height),
        r,
        astra_render::GradientDirection::Horizontal,
        base,
        hi,
    ));
    dl.push(DrawCommand::PopClip);
}

/// Paints a compact scrubbable numeric pill for [`astra_widgets::DragValue`].
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_drag_value(
    rect: Rect,
    label: &str,
    font_size: f32,
    text_col: ColorRgba,
    highlighted: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let r = 5.0;
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius: r,
        color: blend(to_rgba(theme.surface), text_col, 0.08),
    });
    dl.push(DrawCommand::RoundedBorder {
        rect,
        radius: r,
        width: 1.0,
        color: if highlighted {
            to_rgba(theme.accent)
        } else {
            with_alpha(text_col, 0.22)
        },
    });
    let shown = match astra_widgets::ControlState::from_node_parts("DragValue", label, None) {
        Some(astra_widgets::ControlState::DragValue(dv)) => dv.display_text(),
        _ => String::new(),
    };
    if !shown.is_empty() {
        dl.push(DrawCommand::AlignedTextRun {
            rect,
            text: shown,
            font_size: font_size.clamp(10.0, 14.0),
            style: TextWeightStyle::Mono,
            align: TextAlign::Center,
            color: text_col,
        });
    }
}

/// Paints a dual-thumb range track for [`astra_widgets::RangeSlider`] using real normalized
/// fractions decoded from `label`.
pub(super) fn paint_range_slider(
    rect: Rect,
    label: &str,
    text_col: ColorRgba,
    highlighted: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let track_h = 4.0;
    let cy = rect.y + rect.height * 0.5;
    let track = Rect::new(rect.x, cy - track_h * 0.5, rect.width, track_h);
    dl.push(DrawCommand::RoundedRect {
        rect: track,
        radius: 2.0,
        color: blend(to_rgba(theme.surface), text_col, 0.16),
    });
    let (lo, hi) = astra_widgets::RangeSlider::decode_fractions(label);
    let x0 = rect.x + rect.width * lo;
    let x1 = rect.x + rect.width * hi;
    dl.push(DrawCommand::RoundedRect {
        rect: Rect::new(x0, track.y, (x1 - x0).max(0.0), track_h),
        radius: 2.0,
        color: to_rgba(theme.accent),
    });
    for tx in [x0, x1] {
        dl.push(DrawCommand::Circle {
            center: (tx, cy),
            radius: 7.0,
            fill: Some(ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            }),
            stroke: Some((
                1.5,
                if highlighted {
                    to_rgba(theme.accent)
                } else {
                    with_alpha(text_col, 0.35)
                },
            )),
        });
    }
}

/// Paints a rotary dial for [`astra_widgets::Knob`].
pub(super) fn paint_knob(
    rect: Rect,
    label: &str,
    text_col: ColorRgba,
    highlighted: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let radius = (rect.width.min(rect.height) * 0.5 - 3.0).max(8.0);
    let cx = rect.x + rect.width * 0.5;
    let cy = rect.y + rect.height * 0.5;
    let v = parse_unit_float(label, 0.5);
    dl.push(DrawCommand::Circle {
        center: (cx, cy),
        radius,
        fill: Some(blend(to_rgba(theme.surface), text_col, 0.10)),
        stroke: Some((
            1.5,
            if highlighted {
                to_rgba(theme.accent)
            } else {
                with_alpha(text_col, 0.30)
            },
        )),
    });
    let angle = (-225.0 + v * 270.0).to_radians();
    dl.push(DrawCommand::Line {
        start: (cx + angle.cos() * radius * 0.30, cy + angle.sin() * radius * 0.30),
        end: (cx + angle.cos() * radius * 0.78, cy + angle.sin() * radius * 0.78),
        width: 2.0,
        color: to_rgba(theme.accent),
    });
}

/// Paints a numeric field with stepper icons for [`astra_widgets::Spinbox`].
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_spinbox(
    rect: Rect,
    label: &str,
    font_size: f32,
    text_col: ColorRgba,
    highlighted: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let r = 6.0;
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius: r,
        color: to_rgba(theme.surface),
    });
    dl.push(DrawCommand::RoundedBorder {
        rect,
        radius: r,
        width: 1.0,
        color: if highlighted {
            to_rgba(theme.accent)
        } else {
            with_alpha(text_col, 0.28)
        },
    });
    let btn_w = (rect.height - 2.0).clamp(16.0, 26.0);
    let inner_w = (rect.width - btn_w * 2.0).max(0.0);
    let shown = match astra_widgets::ControlState::from_node_parts("Spinbox", label, None) {
        Some(astra_widgets::ControlState::Spinbox(sb)) => sb.format_value(),
        _ => String::new(),
    };
    if !shown.is_empty() {
        dl.push(DrawCommand::AlignedTextRun {
            rect: Rect::new(rect.x + btn_w, rect.y, inner_w, rect.height),
            text: shown,
            font_size: font_size.clamp(10.0, 14.0),
            style: TextWeightStyle::Mono,
            align: TextAlign::Center,
            color: text_col,
        });
    }
    let icon_sz = 10.0;
    let iy = rect.y + (rect.height - icon_sz) * 0.5;
    dl.push(DrawCommand::Icon {
        rect: Rect::new(rect.x + (btn_w - icon_sz) * 0.5, iy, icon_sz, icon_sz),
        name: "minus".into(),
        color: with_alpha(text_col, 0.72),
    });
    dl.push(DrawCommand::Icon {
        rect: Rect::new(
            rect.x + rect.width - btn_w + (btn_w - icon_sz) * 0.5,
            iy,
            icon_sz,
            icon_sz,
        ),
        name: "plus".into(),
        color: with_alpha(text_col, 0.72),
    });
}

/// Paints a sleek multi-tab strip with an active bottom accent indicator for
/// [`astra_widgets::TabRow`].
pub(super) fn paint_tab_row(
    rect: Rect,
    label: &str,
    font_size: f32,
    text_col: ColorRgba,
    hovered: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let bg_mix = if hovered { 0.08 } else { 0.04 };
    dl.push(DrawCommand::FillRect {
        rect,
        color: blend(to_rgba(theme.surface), text_col, bg_mix),
    });
    dl.push(DrawCommand::Hairline {
        x0: rect.x,
        y0: rect.y + rect.height - 0.5,
        x1: rect.x + rect.width,
        y1: rect.y + rect.height - 0.5,
        color: with_alpha(text_col, 0.16),
    });
    let Some(astra_widgets::ControlState::TabRow(tr)) =
        astra_widgets::ControlState::from_node_parts("TabRow", label, None)
    else {
        return;
    };
    let (active, tabs) = (tr.active_index, tr.tabs);
    if tabs.is_empty() {
        return;
    }
    let tab_w = rect.width / tabs.len() as f32;
    let font_sz = font_size.clamp(10.5, 14.0);
    for (idx, tab) in tabs.iter().enumerate() {
        let tx = rect.x + idx as f32 * tab_w;
        let tab_rect = Rect::new(tx, rect.y, tab_w, rect.height);
        let is_active = idx == active;
        dl.push(DrawCommand::AlignedTextRun {
            rect: tab_rect,
            text: (*tab).to_owned(),
            font_size: font_sz,
            style: if is_active {
                TextWeightStyle::SansBold
            } else {
                TextWeightStyle::Sans
            },
            align: TextAlign::Center,
            color: if is_active {
                to_rgba(theme.accent)
            } else {
                with_alpha(text_col, 0.72)
            },
        });
        if is_active {
            dl.push(DrawCommand::RoundedRect {
                rect: Rect::new(tx + 8.0, rect.y + rect.height - 2.5, (tab_w - 16.0).max(0.0), 2.5),
                radius: 1.25,
                color: to_rgba(theme.accent),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_controls_emit_draw_commands_without_panicking() {
        let theme = ThemeTokens::dark();
        let rect = Rect::new(10.0, 10.0, 140.0, 28.0);
        let fg = ColorRgba {
            r: 0.9,
            g: 0.9,
            b: 0.95,
            a: 1.0,
        };
        let mut dl = DisplayList::new();
        paint_radio_group(rect, "Option A", 12.0, fg, true, &theme, &mut dl);
        paint_circular_progress(Rect::new(0.0, 0.0, 28.0, 28.0), "0.65", fg, &theme, &mut dl);
        paint_dropdown_select(rect, "Select…", 12.0, fg, false, false, &theme, &mut dl);
        paint_skeleton(rect, 6.0, fg, &theme, &mut dl);
        paint_drag_value(rect, "42.0", 12.0, fg, true, &theme, &mut dl);
        paint_range_slider(rect, "0.2..0.8", fg, false, &theme, &mut dl);
        paint_knob(Rect::new(0.0, 0.0, 36.0, 36.0), "0.7", fg, true, &theme, &mut dl);
        paint_spinbox(rect, "10", 12.0, fg, false, &theme, &mut dl);
        paint_tab_row(rect, "General", 12.0, fg, false, &theme, &mut dl);
        assert!(dl.commands.len() >= 20);
    }
}
