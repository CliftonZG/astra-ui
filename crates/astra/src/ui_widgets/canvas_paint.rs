//! Layout-anchored custom 2D [`Canvas`] painting and canvas-local pointer/wheel routing.
//!
//! Eliminates hardcoded overlay coordinates by passing the exact Flexbox-measured [`Rect`]
//! (automatically clipped with `PushClip`/`PopClip`) to the registered draw closure, and
//! delivers canvas-local pointer down/drag/move/up/wheel events for pan/zoom cameras,
//! 3D orbit controls, interactive graphs, and simulations.

use crate::runtime::error_boundary::panic_payload_message;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_widgets::Canvas;
use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

pub(crate) type PainterFn = Rc<dyn Fn(Rect, &mut DisplayList)>;
pub(crate) type CanvasPainterMap = HashMap<String, PainterFn>;
pub(crate) type CanvasHandlerMap = HashMap<String, Box<dyn FnMut(CanvasPointerEvent)>>;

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
    static CANVAS_POINTER_HANDLERS: RefCell<CanvasHandlerMap> = RefCell::new(HashMap::new());
    static LAST_CANVAS_FAULT: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

/// Returns and clears the most recent panic caught inside a canvas painter or pointer handler.
#[must_use]
pub fn take_last_canvas_fault() -> Option<(String, String)> {
    LAST_CANVAS_FAULT.with(|slot| slot.borrow_mut().take())
}

/// Stage a draw callback for the next view lowered on this thread. For an already
/// mounted canvas use [`crate::AstraApp::register_canvas_painter`].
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
        map.borrow_mut().insert(key, Box::new(handler));
    });
}

pub(crate) fn dispatch_canvas_pointer(
    handlers: &mut CanvasHandlerMap,
    name: &str,
    event: CanvasPointerEvent,
) -> bool {
    let Some(handler) = handlers.get_mut(name) else {
        return false;
    };
    if let Err(payload) = catch_unwind(AssertUnwindSafe(|| handler(event))) {
        let msg = panic_payload_message(&*payload);
        LAST_CANVAS_FAULT.with(|slot| {
            *slot.borrow_mut() = Some((name.to_owned(), msg));
        });
    }
    true
}

/// Clears staged callbacks. Mounted hosts retain ownership of their callbacks.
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
    Canvas::new(name, width, height).on_build(move |name| register_canvas_painter(name, paint))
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
    Canvas::new(name, width, height).on_build(move |name| {
        register_canvas_painter(name, paint);
        register_canvas_pointer_handler(name, on_pointer);
    })
}

impl crate::AstraApp {
    /// Transfer callbacks once the new tree is valid and its final node IDs are known.
    pub(crate) fn adopt_view_bindings(&mut self) {
        self.field_bindings = super::bindings::take_field_bindings();
        self.field_bindings
            .retain(|name, _| self.named_fields.contains_key(name));
        let mut painters = CANVAS_PAINTERS.take();
        let mut handlers = CANVAS_POINTER_HANDLERS.take();
        if self.canvas_painters.is_empty()
            && self.canvas_handlers.is_empty()
            && painters.is_empty()
            && handlers.is_empty()
        {
            return;
        }
        let mut active = std::collections::HashSet::new();
        for (&id, node) in &self.nodes {
            if node.typed_kind() != astra_widgets::WidgetKind::Canvas {
                continue;
            }
            let Some(name) = node.label.as_deref() else {
                continue;
            };
            active.insert(name);
            if let Some(painter) = painters.remove(name) {
                self.canvas_painters.insert(name.to_owned(), painter);
                self.canvas_handlers.remove(name);
                self.render.mark_paint_dirty(id);
            }
            if let Some(handler) = handlers.remove(name) {
                self.canvas_handlers.insert(name.to_owned(), handler);
            }
        }
        self.canvas_painters
            .retain(|name, _| active.contains(name.as_str()));
        self.canvas_handlers
            .retain(|name, _| active.contains(name.as_str()));
        if let Some((id, name, ..)) = &self.interaction.dragging_canvas {
            let survives = self.nodes.get(id).is_some_and(|node| {
                node.label.as_deref() == Some(name)
                    && self.canvas_handlers.contains_key(name)
                    && node.modifiers.enabled != Some(false)
            });
            if !survives {
                self.interaction.dragging_canvas = None;
            }
        }
    }
}

/// Paints a named [`Canvas`] using its host's registry or an isolated unmounted view.
pub(crate) fn paint_canvas_with_registry(
    name: &str,
    rect: Rect,
    registry: Option<&CanvasPainterMap>,
    dl: &mut DisplayList,
) -> bool {
    let painter = match registry {
        Some(map) => map.get(name).cloned(),
        None => CANVAS_PAINTERS.with_borrow(|map| map.get(name).cloned()),
    };
    let Some(painter) = painter else {
        return false;
    };
    dl.push(DrawCommand::PushClip { rect });
    let cmd_mark = dl.commands.len();
    if let Err(payload) = catch_unwind(AssertUnwindSafe(|| painter(rect, dl))) {
        dl.commands.truncate(cmd_mark);
        let msg = panic_payload_message(&*payload);
        LAST_CANVAS_FAULT.with(|slot| {
            *slot.borrow_mut() = Some((name.to_owned(), msg.clone()));
        });
        dl.push(DrawCommand::RoundedRect {
            rect,
            radius: 6.0,
            color: ColorRgba {
                r: 0.28,
                g: 0.08,
                b: 0.09,
                a: 0.96,
            },
        });
        dl.push(DrawCommand::AlignedTextRun {
            rect,
            text: format!("Canvas '{name}' fault: {msg}"),
            font_size: 11.0,
            style: TextWeightStyle::Sans,
            align: TextAlign::Center,
            color: ColorRgba {
                r: 1.0,
                g: 0.84,
                b: 0.84,
                a: 1.0,
            },
        });
    }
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

    #[test]
    fn canvas_painter_and_pointer_panics_are_quarantined_safely() {
        let mut painters: CanvasPainterMap = HashMap::new();
        painters.insert(
            "bad_canvas".into(),
            Rc::new(|_r, _dl| panic!("corrupt shader input")),
        );
        let mut dl = DisplayList::default();
        let rect = Rect::new(0.0, 0.0, 120.0, 60.0);
        assert!(paint_canvas_with_registry("bad_canvas", rect, Some(&painters), &mut dl));
        assert!(matches!(dl.commands.first(), Some(DrawCommand::PushClip { .. })));
        assert!(matches!(dl.commands.last(), Some(DrawCommand::PopClip)));
        assert_eq!(
            take_last_canvas_fault(),
            Some(("bad_canvas".into(), "corrupt shader input".into()))
        );

        let mut handlers: CanvasHandlerMap = HashMap::new();
        handlers.insert(
            "bad_canvas".into(),
            Box::new(|_ev| panic!("pointer handler boom")),
        );
        assert!(dispatch_canvas_pointer(
            &mut handlers,
            "bad_canvas",
            CanvasPointerEvent::Down { x: 1.0, y: 1.0, rect }
        ));
        assert_eq!(
            take_last_canvas_fault(),
            Some(("bad_canvas".into(), "pointer handler boom".into()))
        );
    }
}
