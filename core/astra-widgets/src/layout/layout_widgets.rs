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

/// Stateful lazy list supporting sticky headers, scroll-to-index, and overscan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LazyListState {
    pub total_items: usize,
    pub item_height_px: u32,
    pub overscan: usize,
    pub scroll_offset_px: u32,
    pub viewport_height_px: u32,
    pub sticky_header_indices: Vec<usize>,
}

impl LazyListState {
    #[must_use]
    pub fn new(
        total_items: usize,
        item_height_px: u32,
        overscan: usize,
        viewport_height_px: u32,
    ) -> Self {
        Self {
            total_items,
            item_height_px: item_height_px.max(1),
            overscan,
            scroll_offset_px: 0,
            viewport_height_px,
            sticky_header_indices: Vec::new(),
        }
    }
    #[must_use]
    pub fn with_sticky_headers(mut self, mut indices: Vec<usize>) -> Self {
        indices.sort_unstable();
        indices.dedup();
        self.sticky_header_indices = indices;
        self
    }
    #[must_use]
    pub fn max_scroll_px(&self) -> u32 {
        let content_h = (self.total_items as u64).saturating_mul(self.item_height_px as u64);
        content_h
            .saturating_sub(self.viewport_height_px as u64)
            .min(u32::MAX as u64) as u32
    }
    pub fn scroll_by(&mut self, delta_px: i32) {
        self.scroll_offset_px = (self.scroll_offset_px as i64 + delta_px as i64)
            .clamp(0, self.max_scroll_px() as i64) as u32;
    }
    pub fn scroll_to_index(&mut self, index: usize) {
        if self.total_items == 0 {
            self.scroll_offset_px = 0;
            return;
        }
        let raw = (index.min(self.total_items - 1) as u64)
            .saturating_mul(self.item_height_px as u64)
            .min(u32::MAX as u64) as u32;
        self.scroll_offset_px = raw.min(self.max_scroll_px());
    }
    #[must_use]
    pub fn visible_range(&self) -> VirtualRange {
        if self.total_items == 0 {
            return VirtualRange {
                start: 0,
                end: 0,
                offset_y: 0,
            };
        }
        let first = (self.scroll_offset_px / self.item_height_px) as usize;
        let count = (self.viewport_height_px / self.item_height_px) as usize + 1;
        let start = first.saturating_sub(self.overscan).min(self.total_items);
        let end = (first + count + self.overscan).min(self.total_items);
        VirtualRange {
            start,
            end,
            offset_y: (start as u32).saturating_mul(self.item_height_px),
        }
    }
    /// Returns the sticky header index pinned at the top of the current viewport, if any.
    #[must_use]
    pub fn active_sticky_header(&self) -> Option<usize> {
        let first = (self.scroll_offset_px / self.item_height_px) as usize;
        self.sticky_header_indices
            .iter()
            .copied()
            .take_while(|&idx| idx <= first)
            .last()
    }
}

/// Stateful lazy grid supporting multi-column virtualization, sticky header rows, and scroll-to-index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LazyGridState {
    pub total_items: usize,
    pub columns: usize,
    pub row_height_px: u32,
    pub overscan: usize,
    pub scroll_offset_px: u32,
    pub viewport_height_px: u32,
    pub sticky_header_rows: Vec<usize>,
}

impl LazyGridState {
    #[must_use]
    pub fn new(
        total_items: usize,
        columns: usize,
        row_height_px: u32,
        overscan: usize,
        viewport_height_px: u32,
    ) -> Self {
        Self {
            total_items,
            columns: columns.max(1),
            row_height_px: row_height_px.max(1),
            overscan,
            scroll_offset_px: 0,
            viewport_height_px,
            sticky_header_rows: Vec::new(),
        }
    }
    #[must_use]
    pub fn with_sticky_header_rows(mut self, mut rows: Vec<usize>) -> Self {
        rows.sort_unstable();
        rows.dedup();
        self.sticky_header_rows = rows;
        self
    }
    #[must_use]
    pub fn row_count(&self) -> usize {
        self.total_items.div_ceil(self.columns)
    }
    #[must_use]
    pub fn max_scroll_px(&self) -> u32 {
        let content_h = (self.row_count() as u64).saturating_mul(self.row_height_px as u64);
        content_h
            .saturating_sub(self.viewport_height_px as u64)
            .min(u32::MAX as u64) as u32
    }
    pub fn scroll_by(&mut self, delta_px: i32) {
        self.scroll_offset_px = (self.scroll_offset_px as i64 + delta_px as i64)
            .clamp(0, self.max_scroll_px() as i64) as u32;
    }
    pub fn scroll_to_index(&mut self, item_index: usize) {
        if self.total_items == 0 {
            self.scroll_offset_px = 0;
            return;
        }
        let row = item_index.min(self.total_items - 1) / self.columns;
        let raw = (row as u64)
            .saturating_mul(self.row_height_px as u64)
            .min(u32::MAX as u64) as u32;
        self.scroll_offset_px = raw.min(self.max_scroll_px());
    }
    /// Returns the visible item range `[start, end)` and top row `offset_y`.
    #[must_use]
    pub fn visible_range(&self) -> VirtualRange {
        let rows = self.row_count();
        if rows == 0 {
            return VirtualRange {
                start: 0,
                end: 0,
                offset_y: 0,
            };
        }
        let first_row = (self.scroll_offset_px / self.row_height_px) as usize;
        let vis_rows = (self.viewport_height_px / self.row_height_px) as usize + 1;
        let start_row = first_row.saturating_sub(self.overscan).min(rows);
        let end_row = (first_row + vis_rows + self.overscan).min(rows);
        VirtualRange {
            start: (start_row * self.columns).min(self.total_items),
            end: (end_row * self.columns).min(self.total_items),
            offset_y: (start_row as u32).saturating_mul(self.row_height_px),
        }
    }
    #[must_use]
    pub fn active_sticky_header_row(&self) -> Option<usize> {
        let first_row = (self.scroll_offset_px / self.row_height_px) as usize;
        self.sticky_header_rows
            .iter()
            .copied()
            .take_while(|&row| row <= first_row)
            .last()
    }
}
