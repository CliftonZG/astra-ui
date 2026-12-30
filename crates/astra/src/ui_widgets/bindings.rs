//! Concise two-way signal-binding helpers and formatted text macro for Astra UI apps.
//!
//! Cuts repetitive `.get()` + `.on_click(move || sig.update(...))` boilerplate while staying
//! 100% strongly typed and compatible with `#[track_caller]` callsite-keyed handlers.

use astra_reactive::CxSignal;
use astra_widgets::{ModifiedView, ViewExt};
use std::cell::RefCell;
use std::collections::BTreeMap;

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

/// Draggable vertical column resize handle bound to a `CxSignal<f32>` column width.
/// Dragging right widens the column to its left.
#[must_use]
pub fn column_resize_handle(
    id: impl Into<String>,
    height: f32,
    width: CxSignal<f32>,
    min_width: f32,
    max_width: f32,
    line_color: impl Into<[f32; 4]>,
) -> astra_widgets::ModifiedView<astra_widgets::Canvas> {
    build_column_resize_handle(id, height, width, min_width, max_width, line_color.into(), false)
}

/// Draggable vertical column resize handle bound to a `CxSignal<f32>` trailing column width.
/// Dragging left widens the column to its right (ideal for right-aligned numeric tables).
#[must_use]
pub fn column_resize_handle_trailing(
    id: impl Into<String>,
    height: f32,
    width: CxSignal<f32>,
    min_width: f32,
    max_width: f32,
    line_color: impl Into<[f32; 4]>,
) -> astra_widgets::ModifiedView<astra_widgets::Canvas> {
    build_column_resize_handle(id, height, width, min_width, max_width, line_color.into(), true)
}

fn build_column_resize_handle(
    id: impl Into<String>,
    height: f32,
    width: CxSignal<f32>,
    min_width: f32,
    max_width: f32,
    color: [f32; 4],
    invert: bool,
) -> astra_widgets::ModifiedView<astra_widgets::Canvas> {
    let rgba = astra_render::ColorRgba {
        r: color[0],
        g: color[1],
        b: color[2],
        a: color[3],
    };
    crate::ui_widgets::canvas_paint::interactive_canvas_view(
        id,
        6.0,
        height,
        move |rect, dl| {
            let cx = rect.x + rect.width * 0.5;
            dl.push(astra_render::DrawCommand::Line {
                start: (cx, rect.y),
                end: (cx, rect.y + rect.height),
                width: 1.0,
                color: rgba,
            });
        },
        move |ev| {
            if let crate::ui_widgets::canvas_paint::CanvasPointerEvent::Drag { dx, .. } = ev {
                let delta = if invert { -dx } else { dx };
                width.update(|w| *w = (*w + delta).clamp(min_width, max_width));
            }
        },
    )
    .cursor("col-resize")
}

pub(crate) type FieldBindings = BTreeMap<String, CxSignal<String>>;

thread_local! {
    // Only populated during View::into_node. Each host takes its own bindings on mount.
    static PENDING_FIELDS: RefCell<FieldBindings> = const { RefCell::new(BTreeMap::new()) };
}

pub(crate) fn take_field_bindings() -> FieldBindings {
    PENDING_FIELDS.take()
}

/// Discard bindings staged by a view that was lowered but never mounted.
pub fn clear_text_field_binding_shadow() {
    take_field_bindings();
}

/// Two-way bound single-line [`astra_widgets::TextField`] with an explicit `field_id`.
///
/// Edits reach `value` before the next build. External writes replace the buffer on
/// the next frame. Removing the field leaves its signal intact.
#[must_use]
pub fn text_field_bind_id(
    placeholder: impl Into<String>,
    field_id: &str,
    value: CxSignal<String>,
) -> ModifiedView<astra_widgets::TextField> {
    let name = field_id.to_owned();
    ModifiedView::new(crate::ui::text_field(placeholder), move |modifiers| {
        PENDING_FIELDS.with_borrow_mut(|fields| fields.insert(name.clone(), value));
        modifiers.field_id = Some(name);
    })
}
