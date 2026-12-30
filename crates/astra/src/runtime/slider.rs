//! All input sources use the same enabled check and current slider geometry.
use crate::{events::EventOutcome, AstraApp};
use astra_widgets::{invoke_slider_handler, is_slider_action};

impl AstraApp {
    pub(super) fn slider_at(&mut self, id: u64, x: f32) -> Option<EventOutcome> {
        let rect = self.hit_targets.target_by_id(id)?.rect;
        let fraction = (x - rect.x) / rect.width.max(1.);
        let value = if self.layout.effective_rtl(id) {
            1. - fraction
        } else {
            fraction
        };
        self.set_slider_fraction(id, value)
    }

    pub(super) fn adjust_slider(&mut self, id: u64, key: &str) -> Option<EventOutcome> {
        let node = self.nodes.get(&id)?;
        if !node
            .modifiers
            .on_click
            .as_deref()
            .is_some_and(is_slider_action)
        {
            return None;
        }
        let current = node.label.as_deref()?.parse::<f32>().ok()?;
        let right = if self.layout.effective_rtl(id) {
            -0.05
        } else {
            0.05
        };
        let value = match key {
            "ArrowUp" => current + 0.05,
            "ArrowDown" => current - 0.05,
            "ArrowRight" => current + right,
            "ArrowLeft" => current - right,
            "Home" => 0.,
            "End" => 1.,
            _ => return None,
        };
        self.set_slider_fraction(id, value)
    }

    /// Set a bound slider from a normalized position. Pointer input and assistive
    /// technology share the same enabled checks and value callback.
    pub fn set_slider_fraction(&mut self, id: u64, value: f32) -> Option<EventOutcome> {
        if !value.is_finite() || self.overlays.has_modal() || !self.node_enabled(id) {
            return None;
        }
        let hit = self.hit_targets.target_by_id(id)?;
        let action = hit
            .action
            .as_deref()
            .filter(|a| hit.enabled && is_slider_action(a))?;
        let value = value.clamp(0., 1.);
        let handled =
            self.callbacks.invoke_slider(action, value) || invoke_slider_handler(action, value);
        Some(EventOutcome {
            action: Some(action.to_owned()),
            needs_redraw: handled,
            handled,
        })
    }
}
