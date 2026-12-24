//! Unified, enabled-aware activation resolver shared by pointer, keyboard, and accessibility.
//!
//! Pointer press, `Enter`/`Space`, and `AccessibilityAction::Press` all route through
//! [`AstraApp::resolve_activation`] so the enabled gate is enforced in exactly one place.
//!
//! # Extension seam
//!
//! Today activation is a single "press" command carried as the node's `on_click` action
//! string (Decision D1). This module is the seam where a richer typed `SemanticCommand`
//! vocabulary (`Confirm`, `Cancel`, directional selection, ...) would later be introduced:
//! each input path would resolve its key/gesture to a command here, keeping call sites
//! untouched. v1 ships the seam, not the enum.

use crate::AstraApp;

impl AstraApp {
    /// Returns `true` unless the node explicitly declared `.disabled(true)` / `.enabled(false)`.
    /// Unknown node IDs are treated as enabled (there is nothing to gate).
    #[must_use]
    pub(crate) fn node_enabled(&self, id: u64) -> bool {
        self.nodes
            .get(&id)
            .is_none_or(|node| node.modifiers.enabled != Some(false))
    }

    /// Resolves the activation action for `id`, returning the node's `on_click` action
    /// only when the node is enabled. Disabled controls resolve to `None`, so pointer,
    /// keyboard, and assistive-technology activation are all inert uniformly.
    #[must_use]
    pub(crate) fn resolve_activation(&self, id: u64) -> Option<String> {
        if !self.node_enabled(id) {
            return None;
        }
        self.nodes
            .get(&id)
            .and_then(|node| node.modifiers.on_click.clone())
    }
}
