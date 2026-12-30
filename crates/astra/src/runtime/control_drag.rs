//! Typed [`astra_widgets::ControlState`] sync and pointer drag scrubbing for `RangeSlider`,
//! `Knob`, and `DragValue`.

use super::interaction::{ControlDrag, ControlDragKind};
use crate::events::EventOutcome;
use crate::AstraApp;

impl AstraApp {
    /// Synchronizes `self.control_states[node_id]` from the live `ViewNode` in `self.nodes` so
    /// [`AstraApp::control_state`] never drifts after mount or external label edits.
    pub(crate) fn sync_control_state(&mut self, node_id: u64) {
        if let Some(node) = self.nodes.get(&node_id) {
            if let Some(cs) = node.typed_state() {
                self.control_states.insert(node_id, cs);
            }
        }
    }

    /// Ensures `self.control_states[node_id]` is populated and returns a mutable reference so
    /// interactive handlers mutate typed fields directly without re-parsing wire label strings.
    pub(super) fn control_state_mut(
        &mut self,
        node_id: u64,
    ) -> Option<&mut astra_widgets::ControlState> {
        if !self.control_states.contains_key(&node_id) {
            self.sync_control_state(node_id);
        }
        self.control_states.get_mut(&node_id)
    }

    /// Writes the typed [`astra_widgets::ControlState`] back into `self.nodes[node_id]` and marks
    /// the node paint-dirty.
    pub(super) fn commit_control_state(&mut self, node_id: u64) {
        if let (Some(cs), Some(node)) = (
            self.control_states.get(&node_id),
            self.nodes.get_mut(&node_id),
        ) {
            if let Some(encoded) = cs.encode_label() {
                node.label = Some(encoded.into());
            } else if let astra_widgets::ControlState::Chip { selected } = cs {
                node.modifiers.selected = Some(*selected);
            }
            let previous = self.semantics.get(node_id);
            self.semantics.upsert(crate::reconcile::build_semantics(
                node,
                &self.resource_env,
                previous,
            ));
            self.render.mark_paint_dirty(node_id);
        }
    }

    /// Captures a pointer drag for `RangeSlider`, `Knob`, or `DragValue` when pressed.
    pub(crate) fn begin_control_drag(&mut self, node_id: u64, x: f32, y: f32) {
        use astra_widgets::ControlState as CS;
        let Some(rect) = self.layout.rect(node_id) else {
            return;
        };
        let is_rtl = self.layout.effective_rtl(node_id);
        let enabled = self
            .nodes
            .get(&node_id)
            .is_some_and(|n| n.modifiers.enabled != Some(false));
        if !enabled {
            return;
        }
        let Some(state) = self.control_state_mut(node_id) else {
            return;
        };
        let drag = match *state {
            CS::RangeSlider(r) => {
                let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                let target = if is_rtl { 1.0 - frac } else { frac };
                let kind = if (target - r.low_frac).abs() <= (target - r.high_frac).abs() {
                    ControlDragKind::RangeLower
                } else {
                    ControlDragKind::RangeUpper
                };
                ControlDrag {
                    node_id,
                    kind,
                    anchor_x: x,
                    anchor_y: y,
                    start_val: if kind == ControlDragKind::RangeLower {
                        f64::from(r.low_frac)
                    } else {
                        f64::from(r.high_frac)
                    },
                }
            }
            CS::Knob(k) => ControlDrag {
                node_id,
                kind: ControlDragKind::Knob,
                anchor_x: x,
                anchor_y: y,
                start_val: f64::from(k.normalized),
            },
            CS::DragValue(ref d) => ControlDrag {
                node_id,
                kind: ControlDragKind::DragValue,
                anchor_x: x,
                anchor_y: y,
                start_val: d.value,
            },
            _ => return,
        };
        self.interaction.dragging_control = Some(drag);
    }

    /// Updates an active `RangeSlider`, `Knob`, or `DragValue` pointer drag.
    pub(crate) fn drag_control(&mut self, x: f32, y: f32) -> (bool, Option<String>) {
        use astra_widgets::ControlState as CS;
        let Some(drag) = self.interaction.dragging_control else {
            return (false, None);
        };
        let Some(rect) = self.layout.rect(drag.node_id) else {
            return (false, None);
        };
        let is_rtl = self.layout.effective_rtl(drag.node_id);
        let precision = self.interaction.precision_scale();
        let base_action = self
            .nodes
            .get(&drag.node_id)
            .and_then(|n| n.modifiers.on_click.clone());
        let callback = base_action
            .as_ref()
            .filter(|id| astra_widgets::is_click_action(id))
            .cloned();
        let Some(state) = self.control_state_mut(drag.node_id) else {
            return (false, None);
        };
        let action = match (drag.kind, state) {
            (ControlDragKind::RangeLower | ControlDragKind::RangeUpper, CS::RangeSlider(r)) => {
                let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                let target = if is_rtl { 1.0 - frac } else { frac };
                if drag.kind == ControlDragKind::RangeLower {
                    r.low_frac = target.min(r.high_frac);
                } else {
                    r.high_frac = target.max(r.low_frac);
                }
                format!(
                    "{}:{:.2}..{:.2}",
                    base_action.unwrap_or_else(|| format!("range:{}", drag.node_id)),
                    r.low_frac,
                    r.high_frac
                )
            }
            (ControlDragKind::Knob, CS::Knob(k)) => {
                // Upward vertical drag increases knob value (Shift = 0.2x fine precision).
                let dy = drag.anchor_y - y;
                let next = (drag.start_val + f64::from(dy) * 0.005 * precision).clamp(0.0, 1.0);
                k.normalized = next as f32;
                format!(
                    "{}:{next:.2}",
                    base_action.unwrap_or_else(|| format!("knob:{}", drag.node_id))
                )
            }
            (ControlDragKind::DragValue, CS::DragValue(d)) => {
                let dx = f64::from(x - drag.anchor_x);
                let next = (drag.start_val + dx * d.speed * 0.25 * precision).clamp(d.min, d.max);
                d.value = next;
                format!(
                    "{}:{}",
                    base_action.unwrap_or_else(|| format!("drag_value:{}", drag.node_id)),
                    format_num(next)
                )
            }
            _ => return (false, None),
        };
        self.commit_control_state(drag.node_id);
        (true, Some(callback.unwrap_or(action)))
    }

    /// Releases any active control drag capture.
    pub(crate) fn end_control_drag(&mut self) -> bool {
        self.interaction.dragging_control.take().is_some()
    }

    /// Cancels an active control drag on `Escape`, restoring its pre-drag value.
    pub(crate) fn cancel_control_drag(&mut self) -> Option<EventOutcome> {
        use astra_widgets::ControlState as CS;
        let drag = self.interaction.dragging_control.take()?;
        let state = self.control_state_mut(drag.node_id)?;
        match (drag.kind, state) {
            (ControlDragKind::RangeLower | ControlDragKind::RangeUpper, CS::RangeSlider(r)) => {
                if drag.kind == ControlDragKind::RangeLower {
                    r.low_frac = (drag.start_val as f32).clamp(0.0, r.high_frac);
                } else {
                    r.high_frac = (drag.start_val as f32).clamp(r.low_frac, 1.0);
                }
            }
            (ControlDragKind::Knob, CS::Knob(k)) => {
                k.normalized = drag.start_val.clamp(0.0, 1.0) as f32;
            }
            (ControlDragKind::DragValue, CS::DragValue(d)) => {
                d.value = drag.start_val;
            }
            _ => return None,
        }
        self.commit_control_state(drag.node_id);
        Some(EventOutcome {
            action: None,
            needs_redraw: true,
            handled: true,
        })
    }
}

pub(super) fn format_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{:.0}", v.round())
    } else {
        format!("{v:.2}")
    }
}
