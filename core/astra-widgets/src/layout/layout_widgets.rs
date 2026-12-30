//! Structural layout widgets and virtualized lazy list/grid state models.

use crate::view::{View, ViewId, ViewModifier, ViewNode};
use crate::virtual_list::VirtualRange;
use serde::{Deserialize, Serialize};

fn leaf_node(
    next_id: &mut u64,
    kind: &str,
    label: Option<String>,
    modifiers: ViewModifier,
) -> ViewNode {
    let id = ViewId(*next_id);
    *next_id += 1;
    ViewNode {
        id,
        kind: kind.into(),
        label: label.map(Into::into),
        spacing: 0.0,
        modifiers,
        children: Vec::new(),
    }
}

/// Top-level application layout shell with optional bars, rail, drawer, and FAB.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scaffold {
    pub top_bar: Option<String>,
    pub bottom_bar: Option<String>,
    pub floating_action: Option<String>,
    pub drawer_open: bool,
    pub rail_visible: bool,
    pub content_padding: f32,
    pub modifiers: ViewModifier,
}

impl Scaffold {
    #[must_use]
    pub fn new() -> Self {
        Self {
            top_bar: None,
            bottom_bar: None,
            floating_action: None,
            drawer_open: false,
            rail_visible: false,
            content_padding: 0.0,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn top_bar(mut self, title: impl Into<String>) -> Self {
        self.top_bar = Some(title.into());
        self
    }
    #[must_use]
    pub fn bottom_bar(mut self, label: impl Into<String>) -> Self {
        self.bottom_bar = Some(label.into());
        self
    }
    #[must_use]
    pub fn floating_action(mut self, label: impl Into<String>) -> Self {
        self.floating_action = Some(label.into());
        self
    }
    #[must_use]
    pub fn rail_visible(mut self, visible: bool) -> Self {
        self.rail_visible = visible;
        self
    }
    #[must_use]
    pub fn content_padding(mut self, px: f32) -> Self {
        self.content_padding = px.max(0.0);
        self
    }
    pub fn set_drawer_open(&mut self, open: bool) {
        self.drawer_open = open;
    }
}

impl Default for Scaffold {
    fn default() -> Self {
        Self::new()
    }
}
impl View for Scaffold {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        leaf_node(next_id, "Scaffold", self.top_bar, self.modifiers)
    }
}

/// Shared tab or navigation destination entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabItem {
    pub id: String,
    pub label: String,
    pub badge_count: Option<u32>,
    pub disabled: bool,
}

impl TabItem {
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            badge_count: None,
            disabled: false,
        }
    }
    #[must_use]
    pub fn badge(mut self, count: u32) -> Self {
        self.badge_count = Some(count);
        self
    }
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// Horizontal tab strip with active selection and scrollable overflow flag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabRow {
    pub tabs: Vec<TabItem>,
    pub active_index: usize,
    pub scrollable: bool,
    pub modifiers: ViewModifier,
}

impl TabRow {
    #[must_use]
    pub fn new(tabs: Vec<TabItem>, active_index: usize) -> Self {
        let clamped = if tabs.is_empty() {
            0
        } else {
            active_index.min(tabs.len() - 1)
        };
        Self {
            tabs,
            active_index: clamped,
            scrollable: false,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn scrollable(mut self, scrollable: bool) -> Self {
        self.scrollable = scrollable;
        self
    }
    pub fn select(&mut self, index: usize) -> bool {
        if self.tabs.get(index).is_some_and(|t| !t.disabled) {
            self.active_index = index;
            true
        } else {
            false
        }
    }
    #[must_use]
    pub fn active_tab(&self) -> Option<&TabItem> {
        self.tabs.get(self.active_index)
    }

    /// Compose a custom strip while retaining `TabList`/`Tab` accessibility roles,
    /// `selected` state, and each enabled tab's action. The content builder supplies
    /// presentation; an outer scroll view can own overflow.
    #[must_use]
    pub fn strip<V: View + 'static>(
        &self,
        spacing: f32,
        mut content: impl FnMut(&TabItem, bool) -> V,
    ) -> crate::HStack {
        use crate::{SemanticsRoleTag, ViewExt};
        let mut row = crate::HStack::new(spacing);
        row.modifiers = self.modifiers.clone();
        if row.modifiers.role.is_none() {
            row.modifiers.role = Some(SemanticsRoleTag::TabList);
        }
        for (i, tab) in self.tabs.iter().enumerate() {
            let active = i == self.active_index;
            let item = content(tab, active)
                .role(SemanticsRoleTag::Tab)
                .selected(active)
                .a11y_label(tab.label.clone());
            row = if tab.disabled {
                row.push(item.disabled(true).opacity(0.45))
            } else {
                row.push(item.on_click_id(tab.id.clone()))
            };
        }
        row
    }
}

impl TabRow {
    /// Decodes `(active_index, tab_labels)` encoded into [`ViewNode::label`].
    #[must_use]
    pub fn decode_label(raw: &str) -> (usize, Vec<&str>) {
        let mut parts = raw.split('\x1f');
        if let Some(first) = parts.next() {
            if let Ok(idx) = first.parse::<usize>() {
                let labels: Vec<&str> = parts.collect();
                if !labels.is_empty() {
                    return (idx.min(labels.len() - 1), labels);
                }
            }
        }
        if raw.is_empty() {
            (0, Vec::new())
        } else {
            (0, vec![raw])
        }
    }
}

impl View for TabRow {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let label = if self.tabs.is_empty() {
            None
        } else {
            let names: Vec<&str> = self.tabs.iter().map(|t| t.label.as_str()).collect();
            Some(format!("{}\x1f{}", self.active_index, names.join("\x1f")))
        };
        leaf_node(next_id, "TabRow", label, self.modifiers)
    }
}

/// Compact vertical navigation rail suitable for tablet and desktop layouts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavigationRail {
    pub items: Vec<TabItem>,
    pub selected_index: usize,
    pub expanded: bool,
    pub modifiers: ViewModifier,
}

impl NavigationRail {
    #[must_use]
    pub fn new(items: Vec<TabItem>, selected_index: usize) -> Self {
        let clamped = if items.is_empty() {
            0
        } else {
            selected_index.min(items.len() - 1)
        };
        Self {
            items,
            selected_index: clamped,
            expanded: false,
            modifiers: ViewModifier::default(),
        }
    }
    pub fn select(&mut self, index: usize) -> bool {
        if self.items.get(index).is_some_and(|i| !i.disabled) {
            self.selected_index = index;
            true
        } else {
            false
        }
    }
    pub fn toggle_expanded(&mut self) -> bool {
        self.expanded = !self.expanded;
        self.expanded
    }
}

impl View for NavigationRail {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let label = self.items.get(self.selected_index).map(|i| i.label.clone());
        leaf_node(next_id, "NavigationRail", label, self.modifiers)
    }
}

/// Slide-out or persistent navigation drawer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavigationDrawer {
    pub items: Vec<TabItem>,
    pub selected_index: usize,
    pub open: bool,
    pub modal: bool,
    pub modifiers: ViewModifier,
}

impl NavigationDrawer {
    #[must_use]
    pub fn new(items: Vec<TabItem>, modal: bool) -> Self {
        Self {
            items,
            selected_index: 0,
            open: !modal,
            modal,
            modifiers: ViewModifier::default(),
        }
    }
    pub fn open(&mut self) {
        self.open = true;
    }
    pub fn close(&mut self) {
        self.open = false;
    }
    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.open
    }
    pub fn select(&mut self, index: usize) -> bool {
        if self.items.get(index).is_some_and(|i| !i.disabled) {
            self.selected_index = index;
            if self.modal {
                self.open = false;
            }
            true
        } else {
            false
        }
    }
}

impl View for NavigationDrawer {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let label = self.items.get(self.selected_index).map(|i| i.label.clone());
        leaf_node(next_id, "NavigationDrawer", label, self.modifiers)
    }
}

/// Individual collapsible section inside an [`Accordion`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccordionSection {
    pub id: String,
    pub title: String,
    pub expanded: bool,
}

/// Expandable/collapsible section group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Accordion {
    pub sections: Vec<AccordionSection>,
    pub allow_multiple: bool,
    pub modifiers: ViewModifier,
}

impl Accordion {
    #[must_use]
    pub fn new(sections: Vec<AccordionSection>, allow_multiple: bool) -> Self {
        Self {
            sections,
            allow_multiple,
            modifiers: ViewModifier::default(),
        }
    }
    pub fn toggle(&mut self, id: &str) -> bool {
        let Some(target_idx) = self.sections.iter().position(|s| s.id == id) else {
            return false;
        };
        let next_state = !self.sections[target_idx].expanded;
        if next_state && !self.allow_multiple {
            for (idx, section) in self.sections.iter_mut().enumerate() {
                section.expanded = idx == target_idx;
            }
        } else {
            self.sections[target_idx].expanded = next_state;
        }
        true
    }
    pub fn expand_all(&mut self) {
        if self.allow_multiple {
            for section in &mut self.sections {
                section.expanded = true;
            }
        } else if let Some(first) = self.sections.first_mut() {
            first.expanded = true;
        }
    }
    pub fn collapse_all(&mut self) {
        for section in &mut self.sections {
            section.expanded = false;
        }
    }
    #[must_use]
    pub fn is_expanded(&self, id: &str) -> bool {
        self.sections.iter().any(|s| s.id == id && s.expanded)
    }
}

impl View for Accordion {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        leaf_node(
            next_id,
            "Accordion",
            Some(format!("{} sections", self.sections.len())),
            self.modifiers,
        )
    }
}

mod lazy;
pub use lazy::{LazyGridState, LazyListState};
