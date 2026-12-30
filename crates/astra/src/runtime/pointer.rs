//! Pointer hit testing, gestures and activation of the current view.
use crate::text_input::field_cursor_at_x;
use crate::AstraApp;
use astra_render::{DisplayList, Rect};
use astra_widgets::ScrollPhase;

impl AstraApp {
    /// Dispatches a pointer scroll/trackpad gesture to the topmost scrollable container at `(x, y)`
    /// using [`astra_widgets::ScrollState2D::scroll_axis_locked`]. Returns `true` only when the offset changed.
    pub fn handle_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, phase: ScrollPhase) -> bool {
        if self.overlays.has_modal() {
            return false;
        }
        if phase == ScrollPhase::Started {
            self.scroll_gesture = true;
            for state in self.scroll_states.values_mut() {
                state.begin_gesture();
            }
        }
        let changed = self.scroll_at_point(x, y, dx, dy);
        if !self.scroll_gesture || matches!(phase, ScrollPhase::Ended | ScrollPhase::Cancelled) {
            self.end_scroll_gesture();
        }
        changed
    }

    /// True while a canvas is consuming events that can change its model.
    pub fn is_dragging_canvas(&self) -> bool {
        self.interaction.dragging_canvas.is_some()
    }

    /// Updates pointer hover state and marks ONLY changed nodes paint-dirty.
    pub fn pointer_move(&mut self, x: f32, y: f32) -> Option<u64> {
        if let Some((prev, next)) = self.hit_targets.update_hover(x, y) {
            if let Some(id) = prev {
                self.render.mark_paint_dirty(id);
            }
            if let Some(id) = next {
                self.render.mark_paint_dirty(id);
            }
        }
        self.hit_targets.hovered_id()
    }

    /// Clears pointer hover state (e.g. on `WindowEvent::CursorLeft`) and marks the previously
    /// hovered node paint-dirty so highlights never stick outside the window.
    pub fn clear_hover(&mut self) -> bool {
        if let Some(prev) = self.hit_targets.clear_hover() {
            self.render.mark_paint_dirty(prev);
            return true;
        }
        false
    }

    /// Resolve an `on_right_click` action at `(x, y)` without moving focus (for context menus).
    pub fn pointer_right_click(&mut self, x: f32, y: f32) -> Option<String> {
        if self.overlays.has_modal() {
            return None;
        }
        self.hit_targets.dispatch_right_click(x, y)
    }

    /// Registers a per-app custom [`Canvas`](astra_widgets::Canvas) draw callback owned directly
    /// by this [`AstraApp`] (no cross-window `thread_local!` bleed).
    pub fn register_canvas_painter(
        &mut self,
        name: impl Into<String>,
        paint: impl Fn(Rect, &mut DisplayList) + 'static,
    ) {
        let name = name.into();
        for (&id, node) in &self.nodes {
            if node.typed_kind() == astra_widgets::WidgetKind::Canvas
                && node.label.as_deref() == Some(&name)
            {
                self.render.mark_paint_dirty(id);
            }
        }
        self.canvas_painters.insert(name, std::rc::Rc::new(paint));
    }

    /// Returns the typed [`astra_widgets::ControlState`] for `node_id`, if any.
    #[must_use]
    pub fn control_state(&self, node_id: u64) -> Option<&astra_widgets::ControlState> {
        self.control_states.get(&node_id)
    }

    /// Dispatches a primary click at `(x, y)`, updating focus and placing the text caret.
    pub fn pointer_click(&mut self, x: f32, y: f32) -> Option<String> {
        if self.overlays.has_modal() {
            return None;
        }
        let was_focus_visible = self.hit_targets.focus_visible();
        let outcome = self.hit_targets.dispatch_click(x, y);
        if let Some((prev, next)) = outcome.focus_change {
            if let Some(id) = prev {
                self.render.mark_paint_dirty(id);
            }
            if let Some(id) = next {
                self.render.mark_paint_dirty(id);
            }
        } else if was_focus_visible && !self.hit_targets.focus_visible() {
            if let Some(id) = self.hit_targets.focused_id() {
                self.render.mark_paint_dirty(id);
            }
        }
        let action = if outcome.preserved_focus {
            outcome.action
        } else if let Some(fid) = self.hit_targets.focused_id() {
            if let (Some(node), Some(lr)) = (self.nodes.get(&fid), self.layout.rect(fid)) {
                if node.typed_kind() == astra_widgets::WidgetKind::TextField {
                    let host_rtl = self.layout.effective_rtl(fid);
                    let state = self.text_states.entry(fid).or_default();
                    state.cursor =
                        field_cursor_at_x(state, node, lr, x, host_rtl, &mut self.text_engine);
                    state.clear_selection();
                    self.render.mark_paint_dirty(fid);
                }
            }
            self.handle_control_pointer_click(fid, x, y, outcome.action)
        } else {
            outcome.action
        };
        if let Some(ref act) = action {
            self.callbacks.invoke_click(act);
        }
        action
    }
}
