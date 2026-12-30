//! View-tree-level accessibility semantics and deterministic keyboard focus manager.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Semantic role exposed to VoiceOver, NVDA, TalkBack, and ATK.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SemanticsRole {
    Window,
    Group,
    Text,
    Button,
    TextField,
    Checkbox,
    Switch,
    Slider,
    List,
    ListItem,
    /// Navigational hyperlink (ARIA `role="link"`, AccessKit `Link`).
    Link,
    Dialog,
    /// Interactive, resizable divider between two panes (maps to macOS AX split group,
    /// AccessKit `Splitter`, ARIA `role="separator"` with a focusable resize handle).
    Splitter,
    /// Selectable tab inside a tab list (macOS AX `AXRadioButton`/tab, AccessKit `Tab`,
    /// ARIA `role="tab"`).
    Tab,
    /// Container of selectable tabs (AccessKit `TabList`, ARIA `role="tablist"`).
    TabList,
}

/// Dynamic accessibility state flags.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SemanticsState {
    pub focused: bool,
    pub disabled: bool,
    /// Checkable state for checkboxes, switches, and toggle buttons (maps to ARIA `aria-checked`).
    pub checked: Option<bool>,
    /// Selection state for tabs, list items, nav rows, and other single/multi-select widgets
    /// (maps to ARIA `aria-selected`). Distinct from [`Self::checked`]: a selected tab is not a
    /// checked checkbox, and a screen reader announces the two differently.
    pub selected: Option<bool>,
    pub value: Option<String>,
}

/// Action initiated by assistive technology.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccessibilityAction {
    Press,
    Focus,
    Increment,
    Decrement,
    Dismiss,
    /// Scroll a scrollable container or virtualized list forward by one page.
    ScrollForward,
    /// Scroll a scrollable container or virtualized list backward by one page.
    ScrollBackward,
    /// Bring a specific logical item index into view in a virtualized list.
    ScrollToIndex(usize),
}

/// Single node in the platform-independent accessibility tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticsNode {
    pub id: u64,
    pub role: SemanticsRole,
    pub label: String,
    pub state: SemanticsState,
    pub children: Vec<u64>,
    /// Logical viewport bounds `[x, y, width, height]` rounded to integer pixels for
    /// AccessKit / VoiceOver / Windows Narrator hit-testing and focus rings.
    #[serde(default)]
    pub bounds: Option<[i32; 4]>,
}

/// Retained accessibility semantics tree synchronized with native platform adapters.
#[derive(Debug, Clone, Default)]
pub struct SemanticsTree {
    nodes: BTreeMap<u64, SemanticsNode>,
}

impl SemanticsTree {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn upsert(&mut self, node: SemanticsNode) {
        self.nodes.insert(node.id, node);
    }

    #[must_use]
    pub fn get(&self, id: u64) -> Option<&SemanticsNode> {
        self.nodes.get(&id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Removes and returns the node with the given `id`, if present.
    pub fn remove(&mut self, id: u64) -> Option<SemanticsNode> {
        self.nodes.remove(&id)
    }

    /// Updates the logical bounds `[x, y, width, height]` of an existing node if present.
    pub fn set_bounds(&mut self, id: u64, bounds: [i32; 4]) {
        if let Some(node) = self.nodes.get_mut(&id) {
            node.bounds = Some(bounds);
        }
    }

    /// Publish the current value without replacing the node's role, name, or focus.
    pub fn set_value(&mut self, id: u64, value: &str) {
        if let Some(node) = self.nodes.get_mut(&id) {
            if node.state.value.as_deref() != Some(value) {
                node.state.value = Some(value.to_owned());
            }
        }
    }

    /// Updates the `focused` flag for every node so only `focused_id` is marked focused.
    pub fn set_focused(&mut self, focused_id: Option<u64>) {
        for (&id, node) in &mut self.nodes {
            node.state.focused = focused_id == Some(id);
        }
    }

    /// Iterates over all `(id, node)` pairs in ascending ID order.
    pub fn iter(&self) -> impl Iterator<Item = (&u64, &SemanticsNode)> {
        self.nodes.iter()
    }

    /// Returns the sorted IDs of nodes that were added or changed compared to `prev`.
    #[must_use]
    pub fn diff_ids(&self, prev: &SemanticsTree) -> Vec<u64> {
        self.nodes
            .iter()
            .filter_map(|(&id, node)| match prev.nodes.get(&id) {
                Some(old) if old == node => None,
                _ => Some(id),
            })
            .collect()
    }
}

/// Live-region announcement dispatched to assistive technologies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessibilityAnnouncement {
    pub message: String,
    pub polite: bool,
}

/// OCP port for synchronizing accessibility semantics trees with native platform bridges.
pub trait AccessibilityBridgePort {
    /// Synchronizes the latest semantics tree snapshot to the platform bridge.
    fn sync_tree(&mut self, tree: &SemanticsTree);
    /// Dispatches a screen-reader live-region announcement.
    fn announce(&mut self, announcement: &AccessibilityAnnouncement);
    /// Updates the platform accessibility focus to `node_id`, or clears it when `None`.
    fn set_focus(&mut self, node_id: Option<u64>);
}

/// Recording no-op accessibility bridge for headless hosts and unit tests.
#[derive(Debug, Clone, Default)]
pub struct NoopAccessibilityBridge {
    pub sync_count: usize,
    pub last_focus: Option<u64>,
    pub announcements: Vec<AccessibilityAnnouncement>,
}

impl NoopAccessibilityBridge {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl AccessibilityBridgePort for NoopAccessibilityBridge {
    fn sync_tree(&mut self, _tree: &SemanticsTree) {
        self.sync_count += 1;
    }

    fn announce(&mut self, announcement: &AccessibilityAnnouncement) {
        self.announcements.push(announcement.clone());
    }

    fn set_focus(&mut self, node_id: Option<u64>) {
        self.last_focus = node_id;
    }
}

/// Manages Tab/Shift-Tab keyboard focus traversal and optional modal focus traps.
#[derive(Debug, Clone, Default)]
pub struct FocusManager {
    order: Vec<u64>,
    current: Option<u64>,
}

impl FocusManager {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the active focus traversal order.
    pub fn set_order(&mut self, ids: Vec<u64>) {
        self.order = ids;
        if let Some(cur) = self.current {
            if !self.order.contains(&cur) {
                self.current = self.order.first().copied();
            }
        }
    }

    /// Explicitly focuses `id` if it is focusable.
    pub fn focus(&mut self, id: u64) -> bool {
        if self.order.contains(&id) {
            self.current = Some(id);
            true
        } else {
            false
        }
    }

    /// Moves focus forward (`Tab`), wrapping around cleanly.
    pub fn focus_next(&mut self) -> Option<u64> {
        if self.order.is_empty() {
            return None;
        }
        let next_idx = self
            .current
            .and_then(|cur| self.order.iter().position(|&id| id == cur))
            .map_or(0, |i| (i + 1) % self.order.len());
        self.current = Some(self.order[next_idx]);
        self.current
    }

    /// Moves focus backward (`Shift-Tab`), wrapping around cleanly.
    pub fn focus_prev(&mut self) -> Option<u64> {
        if self.order.is_empty() {
            return None;
        }
        let prev_idx = self
            .current
            .and_then(|cur| self.order.iter().position(|&id| id == cur))
            .map_or(self.order.len() - 1, |i| {
                if i == 0 {
                    self.order.len() - 1
                } else {
                    i - 1
                }
            });
        self.current = Some(self.order[prev_idx]);
        self.current
    }

    #[must_use]
    pub fn focused(&self) -> Option<u64> {
        self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_node(id: u64, label: &str) -> SemanticsNode {
        SemanticsNode {
            id,
            role: SemanticsRole::Button,
            label: label.to_owned(),
            state: SemanticsState::default(),
            children: vec![],
            bounds: None,
        }
    }

    #[test]
    fn semantics_tree_diff_ids_reports_added_and_changed() {
        let mut prev = SemanticsTree::new();
        prev.upsert(sample_node(1, "Save"));
        prev.upsert(sample_node(2, "Cancel"));
        prev.upsert(sample_node(3, "Delete"));

        let mut next = prev.clone();
        next.remove(3);
        next.upsert(sample_node(2, "Close"));
        next.upsert(sample_node(4, "Help"));

        assert_eq!(next.diff_ids(&prev), vec![2, 4]);
        assert!(next.diff_ids(&next).is_empty());
        assert_eq!(
            next.iter().map(|(&id, _)| id).collect::<Vec<_>>(),
            vec![1, 2, 4]
        );
    }

    #[test]
    fn disabled_node_round_trips_through_serde() {
        let node = SemanticsNode {
            id: 9,
            role: SemanticsRole::Link,
            label: "Docs".to_owned(),
            state: SemanticsState {
                focused: false,
                disabled: true,
                checked: Some(true),
                selected: Some(false),
                value: None,
            },
            children: vec![],
            bounds: Some([12, 24, 100, 32]),
        };
        let json = serde_json::to_string(&node).unwrap();
        let decoded: SemanticsNode = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, node);
        assert!(decoded.state.disabled);
        assert_eq!(decoded.state.checked, Some(true));
        assert_eq!(decoded.state.selected, Some(false));
        assert_eq!(decoded.role, SemanticsRole::Link);
    }

    #[test]
    fn semantics_tree_remove_returns_removed_node() {
        let mut tree = SemanticsTree::new();
        let node = sample_node(7, "Open");
        tree.upsert(node.clone());

        assert_eq!(tree.remove(7), Some(node));
        assert_eq!(tree.remove(7), None);
        assert!(tree.is_empty());
    }

    #[test]
    fn noop_accessibility_bridge_records_calls() {
        let mut bridge = NoopAccessibilityBridge::new();
        let tree = SemanticsTree::new();
        let announcement = AccessibilityAnnouncement {
            message: "Saved".to_owned(),
            polite: true,
        };

        bridge.sync_tree(&tree);
        bridge.sync_tree(&tree);
        bridge.set_focus(Some(42));
        bridge.announce(&announcement);

        assert_eq!(bridge.sync_count, 2);
        assert_eq!(bridge.last_focus, Some(42));
        assert_eq!(bridge.announcements, vec![announcement]);

        bridge.set_focus(None);
        assert_eq!(bridge.last_focus, None);
    }
}
