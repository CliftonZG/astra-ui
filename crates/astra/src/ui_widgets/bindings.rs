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
    crate::ui::slider(state.get(), min, max)
        .on_slider_change(move |frac| state.set(min + (max - min) * frac.clamp(0.0, 1.0)))
}

/// Two-way bound single-line [`astra_widgets::TextField`] driven directly by a `Copy`
/// `CxSignal<String>`, keyed automatically by its source callsite.
///
/// Use [`text_field_bind_id`] when calling inside a dynamic loop or when you need a specific
/// `field_id` for `app.field_value(...)`.
#[track_caller]
#[must_use]
pub fn text_field_bind(
    placeholder: impl Into<String>,
    value: CxSignal<String>,
) -> ModifiedView<astra_widgets::TextField> {
    let loc = std::panic::Location::caller();
    let auto_id = format!("__bind_{}:{}:{}", loc.file(), loc.line(), loc.column());
    text_field_bind_id(placeholder, &auto_id, value)
}

use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static TEXT_FIELD_SHADOW: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

/// Clears cached shadow values used by [`text_field_bind_id`] on the current thread so
/// isolated mounts and parallel tests never inherit stale field baselines.
pub fn clear_text_field_binding_shadow() {
    TEXT_FIELD_SHADOW.with(|cell| cell.borrow_mut().clear());
}

/// Two-way bound single-line [`astra_widgets::TextField`] with an explicit `field_id`.
///
/// Tracks the previous value per `field_id` so:
/// - Typing in the field updates `value` cleanly.
/// - External `value.set(...)` calls (e.g., Preset / Reset buttons) update the field buffer.
/// - Idle redraws perform zero redundant writes.
#[must_use]
pub fn text_field_bind_id(
    placeholder: impl Into<String>,
    field_id: &str,
    value: CxSignal<String>,
) -> ModifiedView<astra_widgets::TextField> {
    let sig_val = value.get();
    let field_val = astra_widgets::current_field_value(field_id);
    TEXT_FIELD_SHADOW.with(|cell| {
        let mut map = cell.borrow_mut();
        match (map.get(field_id).cloned(), field_val) {
            (None, _) => {
                astra_widgets::request_set_field_value(field_id, sig_val.clone());
                map.insert(field_id.to_owned(), sig_val);
            }
            (Some(prev), Some(live)) if live != prev => {
                value.set(live.clone());
                map.insert(field_id.to_owned(), live);
            }
            (Some(prev), _) if sig_val != prev => {
                astra_widgets::request_set_field_value(field_id, sig_val.clone());
                map.insert(field_id.to_owned(), sig_val);
            }
            _ => {}
        }
    });
    crate::ui::text_field(placeholder).field_id(field_id)
}
