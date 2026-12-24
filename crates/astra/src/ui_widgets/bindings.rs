//! Concise two-way signal-binding helpers and formatted text macro for Astra UI apps.
//!
//! Cuts repetitive `.get()` + `.on_click(move || sig.update(...))` boilerplate while staying
//! 100% strongly typed and compatible with `#[track_caller]` callsite-keyed handlers.

use astra_reactive::CxSignal;
use astra_widgets::{ModifiedView, ViewExt};

/// Shorthand for `text(format!(...))`.
#[macro_export]
macro_rules! txt {
    ($($arg:tt)*) => {
        $crate::ui::text(format!($($arg)*))
    };
}

/// Two-way bound toggle switch driven directly by a `Copy` `CxSignal<bool>`.
#[track_caller]
#[must_use]
pub fn switch_bind(
    label: impl Into<String>,
    state: CxSignal<bool>,
) -> ModifiedView<astra_widgets::Switch> {
    crate::ui::switch(label, state.get()).on_click(move || state.update(|v| *v = !*v))
}

/// Two-way bound checkbox driven directly by a `Copy` `CxSignal<bool>`.
#[track_caller]
#[must_use]
pub fn checkbox_bind(
    label: impl Into<String>,
    state: CxSignal<bool>,
) -> ModifiedView<astra_widgets::Checkbox> {
    crate::ui::checkbox(label, state.get()).on_click(move || state.update(|v| *v = !*v))
}

/// Two-way bound slider driven directly by a `Copy` `CxSignal<f32>`.
#[track_caller]
#[must_use]
pub fn slider_bind(
    state: CxSignal<f32>,
    min: f32,
    max: f32,
) -> ModifiedView<astra_widgets::Slider> {
    crate::ui::slider(state.get(), min, max).on_slider_change(move |v| state.set(v))
}
