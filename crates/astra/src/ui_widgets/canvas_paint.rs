//! Layout-anchored custom 2D [`Canvas`] painting and canvas-local pointer/wheel routing.
//!
//! Eliminates hardcoded overlay coordinates by passing the exact Flexbox-measured [`Rect`]
//! (automatically clipped with `PushClip`/`PopClip`) to the registered draw closure, and
//! delivers canvas-local pointer down/drag/move/up/wheel events for pan/zoom cameras,
//! 3D orbit controls, interactive graphs, and simulations.

use astra_render::{DisplayList, DrawCommand, Rect};
use astra_widgets::Canvas;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub(crate) type PainterFn = Rc<dyn Fn(Rect, &mut DisplayList)>;
pub(crate) type CanvasPainterMap = HashMap<String, PainterFn>;
type CanvasPointerFn = Rc<RefCell<dyn FnMut(CanvasPointerEvent)>>;

/// Pointer or wheel event delivered in canvas-local pixel coordinates (`0..rect.width`, `0..rect.height`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CanvasPointerEvent {
    Down { x: f32, y: f32, rect: Rect },
    Drag { x: f32, y: f32, dx: f32, dy: f32, rect: Rect },
    Move { x: f32, y: f32, rect: Rect },
    Up { x: f32, y: f32, rect: Rect },
    Wheel { x: f32, y: f32, dx: f32, dy: f32, rect: Rect },
}

thread_local! {
    static CANVAS_PAINTERS: RefCell<HashMap<String, PainterFn>> = RefCell::new(HashMap::new());
    static CANVAS_POINTER_HANDLERS: RefCell<HashMap<String, CanvasPointerFn>> = RefCell::new(HashMap::new());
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

/// Registers a canvas-local pointer/drag/wheel callback for a named [`Canvas`] node.
pub fn register_canvas_pointer_handler(
    name: impl Into<String>,
    handler: impl FnMut(CanvasPointerEvent) + 'static,
) {
    let key = name.into();
    CANVAS_POINTER_HANDLERS.with(|map| {
        map.borrow_mut().insert(key, Rc::new(RefCell::new(handler)));
    });
}

/// Returns `true` when `name` has a registered canvas pointer handler.
#[must_use]
pub(crate) fn has_canvas_pointer_handler(name: &str) -> bool {
    CANVAS_POINTER_HANDLERS.with(|map| map.borrow().contains_key(name))
}

/// Dispatches a [`CanvasPointerEvent`] to the handler registered under `name`, returning `true` if handled.
pub(crate) fn dispatch_canvas_pointer(name: &str, event: CanvasPointerEvent) -> bool {
    let handler = CANVAS_POINTER_HANDLERS.with(|map| map.borrow().get(name).cloned());
    let Some(handler) = handler else {
        return false;
    };
    let ok = if let Ok(mut f) = handler.try_borrow_mut() {
        f(event);
        true
    } else {
        false
    };
    ok
}

/// Clears all registered custom [`Canvas`] painters and pointer handlers on the current thread.
pub fn clear_canvas_painters() {
    CANVAS_PAINTERS.with(|map| map.borrow_mut().clear());
    CANVAS_POINTER_HANDLERS.with(|map| map.borrow_mut().clear());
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

/// Builds an interactive [`Canvas`] registering both its draw closure and canvas-local
/// pointer/drag/wheel handler in one call.
#[must_use]
pub fn interactive_canvas_view(
    name: impl Into<String>,
    width: f32,
    height: f32,
    paint: impl Fn(Rect, &mut DisplayList) + 'static,
    on_pointer: impl FnMut(CanvasPointerEvent) + 'static,
) -> Canvas {
    let name = name.into();
    register_canvas_painter(name.clone(), paint);
    register_canvas_pointer_handler(name.clone(), on_pointer);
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
    use crate::events::UiEvent;
    use crate::{AstraApp, Constraints, StyleSheet, ThemeTokens};
    use astra_render::ColorRgba;
    use astra_widgets::{HStack, ScrollPhase, VStack};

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

    #[test]
    fn interactive_canvas_receives_local_down_drag_up_and_wheel_events() {
        clear_canvas_painters();
        let log: Rc<RefCell<Vec<CanvasPointerEvent>>> = Rc::new(RefCell::new(Vec::new()));
        let log_cb = Rc::clone(&log);

        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let mut next_id = 1;
        let view = interactive_canvas_view(
            "sim_pad",
            200.0,
            120.0,
            |_r, _dl| {},
            move |ev| log_cb.borrow_mut().push(ev),
        );
        app.mount_view_node(
            astra_widgets::View::into_node(view, &mut next_id),
            Constraints {
                max_width: 400.0,
                max_height: 300.0,
            },
        );

        let down = app.dispatch_event(UiEvent::PointerDown { x: 40.0, y: 30.0 });
        assert!(down.handled);
        let drag = app.dispatch_event(UiEvent::PointerMove { x: 55.0, y: 42.0 });
        assert!(drag.handled);
        let up = app.dispatch_event(UiEvent::PointerUp);
        assert!(up.handled);
        let wheel = app.dispatch_event(UiEvent::Scroll {
            x: 55.0,
            y: 42.0,
            dx: 0.0,
            dy: -12.0,
            phase: ScrollPhase::Moved,
        });
        assert!(wheel.handled);

        let events = log.borrow();
        assert_eq!(events.len(), 4);
        assert!(matches!(events[0], CanvasPointerEvent::Down { .. }));
        assert!(matches!(
            events[1],
            CanvasPointerEvent::Drag { dx, dy, .. } if (dx - 15.0).abs() < 0.01 && (dy - 12.0).abs() < 0.01
        ));
        assert!(matches!(events[2], CanvasPointerEvent::Up { .. }));
        assert!(matches!(
            events[3],
            CanvasPointerEvent::Wheel { dy, .. } if (dy + 12.0).abs() < 0.01
        ));
        clear_canvas_painters();
    }
}
