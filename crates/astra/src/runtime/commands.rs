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

use crate::events::{EventOutcome, PointerButton, UiEvent};
use crate::reconcile::semantics_role_for_node;
use crate::AstraApp;
use astra_platform::SemanticsRole;
use astra_widgets::ViewNode;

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

    /// Moves keyboard focus across enabled `Tab` siblings inside the nearest `TabList`
    /// ancestor on plain `ArrowLeft` / `ArrowRight` / `Home` / `End` (respecting RTL).
    pub(crate) fn handle_tab_roving_key(&mut self, tab_id: u64, key: &str) -> Option<EventOutcome> {
        let is_tab = self
            .nodes
            .get(&tab_id)
            .is_some_and(|n| semantics_role_for_node(n) == SemanticsRole::Tab);
        if !is_tab {
            return None;
        }
        let step = match key {
            "ArrowLeft" | "ArrowRight" | "Home" | "End" => key,
            _ => return None,
        };
        let root = self.widgets.root()?;
        let tab_list = find_nearest_tablist(root, tab_id)?;
        let mut tabs = Vec::new();
        collect_enabled_tabs(tab_list, &mut tabs);
        if tabs.is_empty() {
            return None;
        }
        let cur = tabs.iter().position(|&id| id == tab_id)?;
        let rtl = self.layout.effective_rtl(tab_list.id.0);
        let next_idx = match step {
            "Home" => 0,
            "End" => tabs.len() - 1,
            "ArrowRight" if !rtl => (cur + 1) % tabs.len(),
            "ArrowLeft" if rtl => (cur + 1) % tabs.len(),
            _ => (cur + tabs.len() - 1) % tabs.len(),
        };
        let target = tabs[next_idx];
        let changed = if let Some((prev, next)) = self.hit_targets.set_focus(Some(target)) {
            self.mark_focus_change_dirty(prev, next);
            true
        } else {
            false
        };
        Some(EventOutcome {
            action: None,
            needs_redraw: changed,
            handled: true,
        })
    }

    /// Dispatches a button-aware pointer press (`Primary`/`Secondary`/`Middle` + `click_count`).
    pub(crate) fn dispatch_pointer_button_down(
        &mut self,
        x: f32,
        y: f32,
        button: PointerButton,
        click_count: u8,
    ) -> EventOutcome {
        if let Some(out) = self.dispatch_overlay_pointer_down(x, y, button) {
            return out;
        }
        match button {
            PointerButton::Primary => {
                if click_count >= 2 {
                    if click_count == 2 {
                        let dbl = self
                            .hit_targets
                            .hit_test(x, y)
                            .filter(|t| t.enabled)
                            .and_then(|t| t.on_double_click.clone());
                        if let Some(action) = dbl {
                            return EventOutcome {
                                action: Some(action),
                                needs_redraw: true,
                                handled: true,
                            };
                        }
                    }
                    self.dispatch_event(UiEvent::PointerMultiClick {
                        x,
                        y,
                        count: click_count,
                    })
                } else {
                    self.dispatch_event(UiEvent::PointerDown { x, y })
                }
            }
            PointerButton::Secondary => {
                let action = self
                    .hit_targets
                    .hit_test(x, y)
                    .filter(|t| t.enabled)
                    .and_then(|t| t.on_right_click.clone());
                EventOutcome {
                    handled: action.is_some(),
                    needs_redraw: action.is_some(),
                    action,
                }
            }
            PointerButton::Middle => {
                let action = self
                    .hit_targets
                    .hit_test(x, y)
                    .filter(|t| t.enabled)
                    .and_then(|t| t.on_middle_click.clone());
                EventOutcome {
                    handled: action.is_some(),
                    needs_redraw: action.is_some(),
                    action,
                }
            }
        }
    }

    /// Returns the declared or kind-inferred cursor token (e.g. `"pointer"`, `"text"`,
    /// `"col-resize"`) for the topmost target at `(x, y)`.
    #[must_use]
    pub fn cursor_at(&self, x: f32, y: f32) -> Option<&str> {
        if self.overlays.has_modal() {
            return None;
        }
        let target = self.hit_targets.hit_test(x, y)?;
        if !target.enabled {
            return None;
        }
        if let Some(explicit) = target.cursor.as_deref() {
            return Some(explicit);
        }
        if let Some(node) = self.nodes.get(&target.id) {
            use astra_widgets::WidgetKind as K;
            match node.typed_kind() {
                K::TextField | K::TextEditor | K::TextArea => return Some("text"),
                K::SplitDivider => {
                    let is_vertical = self.nodes.values().any(|parent| {
                        parent.typed_kind() == K::SplitPane
                            && parent.children.iter().any(|c| c.id.0 == target.id)
                            && parent
                                .label
                                .as_deref()
                                .and_then(astra_widgets::SplitSpec::decode)
                                .is_some_and(|spec| {
                                    spec.orientation == astra_widgets::SplitOrientation::Vertical
                                })
                    });
                    return Some(if is_vertical {
                        "row-resize"
                    } else {
                        "col-resize"
                    });
                }
                K::Button
                | K::DockTab
                | K::Switch
                | K::Checkbox
                | K::RadioGroup
                | K::Chip
                | K::SegmentedControl
                | K::DropdownSelect
                | K::TabRow
                | K::Slider
                | K::RangeSlider
                | K::Spinbox => return Some("pointer"),
                K::Knob | K::DragValue => return Some("grab"),
                _ => {}
            }
        }
        target.action.as_ref().map(|_| "pointer")
    }

    /// Returns the declared `on_hover` action id for the topmost target at `(x, y)`.
    #[must_use]
    pub fn hover_action_at(&self, x: f32, y: f32) -> Option<&str> {
        self.hit_targets
            .hit_test(x, y)
            .filter(|t| t.enabled)
            .and_then(|t| t.on_hover.as_deref())
    }
}

fn find_nearest_tablist(node: &ViewNode, target_id: u64) -> Option<&ViewNode> {
    if node.id.0 == target_id {
        return None;
    }
    for child in &node.children {
        if let Some(deeper) = find_nearest_tablist(child, target_id) {
            return Some(deeper);
        }
        if contains_id(child, target_id)
            && semantics_role_for_node(node) == SemanticsRole::TabList
        {
            return Some(node);
        }
    }
    None
}

fn contains_id(node: &ViewNode, target_id: u64) -> bool {
    node.id.0 == target_id || node.children.iter().any(|c| contains_id(c, target_id))
}

fn collect_enabled_tabs(node: &ViewNode, out: &mut Vec<u64>) {
    if semantics_role_for_node(node) == SemanticsRole::Tab && node.modifiers.enabled != Some(false)
    {
        out.push(node.id.0);
    }
    for child in &node.children {
        collect_enabled_tabs(child, out);
    }
}
