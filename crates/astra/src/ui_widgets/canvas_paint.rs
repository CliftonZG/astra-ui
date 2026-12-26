//! Layout-anchored custom 2D [`Canvas`] painting slot.
//!
//! Eliminates hardcoded overlay coordinates by passing the exact Flexbox-measured [`Rect`]
//! (automatically clipped with `PushClip`/`PopClip`) to the registered draw closure.

use astra_render::{DisplayList, DrawCommand, Rect};
use astra_widgets::Canvas;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub(crate) type PainterFn = Rc<dyn Fn(Rect, &mut DisplayList)>;
pub(crate) type CanvasPainterMap = HashMap<String, PainterFn>;

thread_local! {
    static CANVAS_PAINTERS: RefCell<HashMap<String, PainterFn>> = RefCell::new(HashMap::new());
}

/// Registers a custom draw callback for a named [`Canvas`] node.
pub fn register_canvas_painter(
    name: impl Into<String>,
    paint: impl Fn(Rect, &mut DisplayList) + 'static,
) {
    let key = name.into();
    CANVAS_PAINTERS.with(|map| {
        map.borrow_mut().insert(key, Rc::new(paint));
    });
}

/// Clears all registered custom [`Canvas`] painters on the current thread.
pub fn clear_canvas_painters() {
    CANVAS_PAINTERS.with(|map| map.borrow_mut().clear());
}

/// Builds a named [`Canvas`] view and registers its layout-anchored draw closure in one call.
#[must_use]
pub fn canvas_view(
    name: impl Into<String>,
    width: f32,
    height: f32,
    paint: impl Fn(Rect, &mut DisplayList) + 'static,
) -> Canvas {
    let name = name.into();
    register_canvas_painter(name.clone(), paint);
    Canvas::new(name, width, height)
}

/// Drains any staged thread-local painters registered via [`canvas_view`] into an app-owned map.
pub(crate) fn drain_staged_painters() -> HashMap<String, PainterFn> {
    CANVAS_PAINTERS.with(|map| std::mem::take(&mut *map.borrow_mut()))
}

/// Paints a named [`Canvas`] into `dl` using the app-owned registry first, falling back to any
/// staged closure, and wrapping custom commands cleanly in `PushClip`/`PopClip`.
pub(crate) fn paint_canvas_with_registry(
    name: &str,
    rect: Rect,
    registry: Option<&CanvasPainterMap>,
    dl: &mut DisplayList,
) -> bool {
    let painter = registry
        .and_then(|map| map.get(name).cloned())
        .or_else(|| CANVAS_PAINTERS.with(|map| map.borrow().get(name).cloned()));
    let Some(painter) = painter else {
        return false;
    };
    dl.push(DrawCommand::PushClip { rect });
    painter(rect, dl);
    dl.push(DrawCommand::PopClip);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AstraApp, Constraints, StyleSheet, ThemeTokens};
    use astra_render::ColorRgba;
    use astra_widgets::{HStack, VStack};

    #[test]
    fn canvas_view_receives_exact_flexbox_rect_and_balances_clip_stack() {
        clear_canvas_painters();
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let painted_rect = Rc::new(RefCell::new(None));
        let captured = Rc::clone(&painted_rect);
        let mut next_id = 1;
        let view = VStack::new(10.0)
            .push(HStack::new(0.0).push(canvas_view("spark", 120.0, 40.0, move |r, dl| {
                *captured.borrow_mut() = Some(r);
                dl.push(DrawCommand::FillRect {
                    rect: r,
                    color: ColorRgba {
                        r: 0.2,
                        g: 0.8,
                        b: 0.4,
                        a: 1.0,
                    },
                });
            })));
        let node = astra_widgets::View::into_node(view, &mut next_id);
        app.mount_view_node(
            node,
            Constraints {
                max_width: 400.0,
                max_height: 300.0,
            },
        );
        let dl = &app.last_display_list;
        let r = (*painted_rect.borrow()).expect("canvas painter invoked");
        assert!((r.width - 120.0).abs() < 0.5);
        assert!((r.height - 40.0).abs() < 0.5);
        let pushes = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::PushClip { .. }))
            .count();
        let pops = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::PopClip))
            .count();
        assert_eq!(pushes, pops);
        assert!(pushes >= 1);
        clear_canvas_painters();
    }
}
