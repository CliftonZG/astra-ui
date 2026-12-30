//! Route assistive technology actions through the same host as keyboard and pointer input.

use crate::events::EventOutcome;
use crate::scroll::ScrollSpec;
use crate::AstraApp;
use astra_platform::AccessibilityAction;
use astra_widgets::ScrollAxis;

impl AstraApp {
    /// Executes an assistive-technology [`AccessibilityAction`] against `node_id`,
    /// including scrolling virtualized lists to offscreen indices.
    pub fn dispatch_accessibility_action(
        &mut self,
        node_id: u64,
        action: AccessibilityAction,
    ) -> EventOutcome {
        if self.overlays.has_modal() || !self.node_enabled(node_id) {
            return EventOutcome::default();
        }
        let Some(node) = self.nodes.get(&node_id).cloned() else {
            return EventOutcome::default();
        };
        match action {
            AccessibilityAction::Press => {
                let act = self.resolve_activation(node_id);
                EventOutcome {
                    handled: act.is_some(),
                    needs_redraw: act.is_some(),
                    action: act,
                }
            }
            AccessibilityAction::Focus => {
                let focusable = self
                    .hit_targets
                    .target_by_id(node_id)
                    .is_some_and(|t| t.focusable)
                    && self.node_enabled(node_id);
                if !focusable {
                    return EventOutcome::default();
                }
                if let Some((prev, next)) = self.hit_targets.set_focus(Some(node_id)) {
                    self.mark_focus_change_dirty(prev, next);
                    return EventOutcome {
                        action: None,
                        needs_redraw: true,
                        handled: true,
                    };
                }
                EventOutcome {
                    action: None,
                    needs_redraw: false,
                    handled: true,
                }
            }
            AccessibilityAction::ScrollForward | AccessibilityAction::ScrollBackward => {
                let Some(spec) = node.label.as_deref().and_then(ScrollSpec::decode) else {
                    return EventOutcome::default();
                };
                let step = match spec.axis {
                    ScrollAxis::Horizontal => spec.viewport_w.max(spec.item_extent.max(1.0)),
                    ScrollAxis::Vertical => spec.viewport_h.max(spec.item_extent.max(1.0)),
                };
                let delta = if matches!(action, AccessibilityAction::ScrollForward) {
                    step
                } else {
                    -step
                };
                let changed = self.scroll_node_by(node_id, spec, delta);
                EventOutcome {
                    action: None,
                    needs_redraw: changed,
                    handled: true,
                }
            }
            AccessibilityAction::ScrollToIndex(index) => {
                let Some(spec) = node.label.as_deref().and_then(ScrollSpec::decode) else {
                    return EventOutcome::default();
                };
                if spec.total_items == 0 || spec.item_extent <= 0.0 {
                    return EventOutcome::default();
                }
                let stride = spec.item_extent.max(1.0) + node.spacing.max(0.0);
                let target = index.min(spec.total_items - 1) as f32 * stride;
                let state = self.scroll_states.entry(node_id).or_default();
                let prev = (state.offset_x, state.offset_y);
                match spec.axis {
                    ScrollAxis::Horizontal => state.offset_x = target,
                    ScrollAxis::Vertical => state.offset_y = target,
                }
                state.scroll_by(0., 0., spec.viewport_size(), spec.content_size());
                let changed = (state.offset_x - prev.0).abs() > f32::EPSILON
                    || (state.offset_y - prev.1).abs() > f32::EPSILON;
                if changed {
                    self.scroll_dirty = true;
                    self.render.mark_paint_dirty(node_id);
                }
                EventOutcome {
                    action: None,
                    needs_redraw: changed,
                    handled: true,
                }
            }
            AccessibilityAction::Increment | AccessibilityAction::Decrement => {
                let key = if action == AccessibilityAction::Increment {
                    "ArrowUp"
                } else {
                    "ArrowDown"
                };
                if let Some(out) = self.adjust_slider(node_id, key) {
                    return out;
                }
                if node.typed_kind() == astra_widgets::WidgetKind::SplitDivider {
                    let increment = matches!(action, AccessibilityAction::Increment);
                    let outcome = if self.is_dock_divider(node_id) {
                        self.dock_divider_accessibility(node_id, increment)
                    } else {
                        self.split_divider_accessibility(node_id, increment)
                    };
                    if let Some(outcome) = outcome {
                        return outcome;
                    }
                }
                EventOutcome::default()
            }
            AccessibilityAction::Dismiss => EventOutcome::default(),
        }
    }
}
