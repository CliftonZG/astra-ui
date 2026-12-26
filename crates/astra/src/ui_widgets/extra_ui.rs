//! Ergonomic shorthand constructors for extended `astra-widgets` controls.
//!
//! Pairs with [`crate::paint::painter::extra_controls`] and [`crate::measure`] so every control
//! in `astra::prelude` mounts, measures, paints, and exposes accessibility roles out of the box.

use astra_widgets::{
    Badge, Chip, CircularProgress, DragValue, DropdownSelect, Knob, RangeSlider, SegmentedControl,
    Skeleton, Spinbox, TabItem, TabRow,
};

/// Creates a text pill [`Badge`].
#[must_use]
pub fn badge(label: impl Into<String>) -> Badge {
    Badge::text(label)
}

/// Creates a numeric count [`Badge`] (capped at `99+` by default).
#[must_use]
pub fn badge_count(count: u32) -> Badge {
    Badge::count(count)
}

/// Creates a dot notification [`Badge`].
#[must_use]
pub fn badge_dot() -> Badge {
    Badge::dot()
}

/// Creates an assist [`Chip`].
#[must_use]
pub fn chip(label: impl Into<String>) -> Chip {
    Chip::assist(label)
}

/// Creates a filter [`Chip`] reflecting `selected`.
#[must_use]
pub fn filter_chip(label: impl Into<String>, selected: bool) -> Chip {
    Chip::filter(label, selected)
}

/// Creates a [`SegmentedControl`] from string labels with `selected_index`.
#[must_use]
pub fn segmented_control(
    segments: impl IntoIterator<Item = impl Into<String>>,
    selected_index: usize,
) -> SegmentedControl {
    SegmentedControl::new(segments.into_iter().map(Into::into).collect(), selected_index)
}

/// Creates a determinate [`CircularProgress`] ring in `[0.0, 1.0]`.
#[must_use]
pub fn circular_progress(progress: f32) -> CircularProgress {
    CircularProgress::new(progress)
}

/// Creates a [`DropdownSelect`] trigger with placeholder and options.
#[must_use]
pub fn dropdown_select(
    options: impl IntoIterator<Item = impl Into<String>>,
    selected_index: Option<usize>,
    placeholder: impl Into<String>,
) -> DropdownSelect {
    let mut dd = DropdownSelect::new(options.into_iter().map(Into::into).collect(), placeholder);
    dd.selected_index = selected_index;
    dd
}

/// Creates a shimmer [`Skeleton`] placeholder rectangle.
#[must_use]
pub fn skeleton(width: f32, height: f32) -> Skeleton {
    Skeleton::new(width, height)
}

/// Creates a scrubbable numeric [`DragValue`] control.
#[must_use]
pub fn drag_value(value: f64, min: f64, max: f64, step: f64) -> DragValue {
    let mut dv = DragValue::new(value);
    dv.min = min;
    dv.max = max;
    dv.speed = step;
    dv
}

/// Creates a dual-thumb [`RangeSlider`].
#[must_use]
pub fn range_slider(start: f32, end: f32, min: f32, max: f32) -> RangeSlider {
    RangeSlider::new(start, end, min, max)
}

/// Creates a rotary [`Knob`] control.
#[must_use]
pub fn knob(value: f32, min: f32, max: f32) -> Knob {
    Knob::new(value, min, max)
}

/// Creates a numeric [`Spinbox`] with step buttons.
#[must_use]
pub fn spinbox(value: f64, min: f64, max: f64, step: f64) -> Spinbox {
    Spinbox::new(value, min, max, step)
}

/// Creates a [`TabRow`] strip.
#[must_use]
pub fn tab_row(tabs: impl IntoIterator<Item = impl Into<String>>, selected_index: usize) -> TabRow {
    TabRow::new(
        tabs.into_iter()
            .map(|t| {
                let s = t.into();
                TabItem::new(s.clone(), s)
            })
            .collect(),
        selected_index,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AstraApp, Constraints, StyleSheet, ThemeTokens};
    use astra_widgets::{VStack, View};

    #[test]
    fn extra_ui_builders_mount_measure_and_paint_cleanly() {
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let mut next_id = 1;
        let tree = VStack::new(6.0)
            .push(badge("Beta"))
            .push(badge_count(7))
            .push(badge_dot())
            .push(chip("Rust"))
            .push(filter_chip("Active", true))
            .push(segmented_control(["Day", "Week"], 0))
            .push(circular_progress(0.5))
            .push(dropdown_select(["A", "B"], Some(0), "Pick"))
            .push(skeleton(100.0, 14.0))
            .push(drag_value(12.0, 0.0, 100.0, 1.0))
            .push(range_slider(0.2, 0.8, 0.0, 1.0))
            .push(knob(0.5, 0.0, 1.0))
            .push(spinbox(5.0, 0.0, 10.0, 1.0))
            .push(tab_row(["General", "AI"], 0));
        app.mount_view_node(
            tree.into_node(&mut next_id),
            Constraints {
                max_width: 400.0,
                max_height: 800.0,
            },
        );
        assert!(app.last_display_list.commands.len() >= 25);
    }
}
