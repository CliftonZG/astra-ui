use super::*;

/// Paints a compact scrubbable numeric pill for [`astra_widgets::DragValue`].
#[allow(clippy::too_many_arguments)]
pub(in crate::paint::painter) fn paint_drag_value(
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
pub(in crate::paint::painter) fn paint_range_slider(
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
pub(in crate::paint::painter) fn paint_knob(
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
pub(in crate::paint::painter) fn paint_spinbox(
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
