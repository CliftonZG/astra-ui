//! Tabbed docking layout inspired by Freya's `docking`: a [`PaneGrid`] whose panes each hold tabs.
//!
//! Tabs are unique across the whole layout. Closing the last tab of a pane closes the pane
//! (unless it is the only pane left); tabs can be reordered, moved between panes, or split out
//! into a new pane.
//!
//! The model is fully serializable: a [`DockLayout`] round-trips to/from JSON, preserving every
//! pane, its tab list, its active tab, and the full split tree with ratios. A [`DockLayout::VERSION`]
//! field is persisted so future schema migrations stay possible.

use crate::pane_grid::{PaneGrid, PaneId, PaneRect, SplitAxis};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Tabs and the active tab of one dock pane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DockPanel<T> {
    pub tabs: Vec<T>,
    pub active: Option<T>,
}

/// Current serialized-schema version persisted with every [`DockLayout`].
const DOCK_SCHEMA_VERSION: u32 = 1;

/// Default serialized-schema version for persisted [`DockLayout`] values.
fn default_version() -> u32 {
    DOCK_SCHEMA_VERSION
}

/// Docking model over a tiling [`PaneGrid`].
///
/// Serializes as `{ "version", "grid", "panels" }`. `panels` is a JSON object keyed by the
/// pane id's integer rendered as a string (serde's `u64`-key-as-string behavior). The `version`
/// field lets persisted layouts migrate across schema changes; older files without it default to
/// the current version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DockLayout<T> {
    #[serde(default = "default_version")]
    version: u32,
    grid: PaneGrid,
    panels: BTreeMap<PaneId, DockPanel<T>>,
}

impl<T: Clone + PartialEq> DockLayout<T> {
    /// Serialized-schema version persisted with every layout.
    pub const VERSION: u32 = DOCK_SCHEMA_VERSION;

    /// Creates a layout with one panel holding `tabs` (first tab active).
    #[must_use]
    pub fn new(tabs: Vec<T>) -> (Self, PaneId) {
        let (grid, first) = PaneGrid::new();
        let active = tabs.first().cloned();
        let mut panels = BTreeMap::new();
        panels.insert(first, DockPanel { tabs, active });
        (
            Self {
                version: Self::VERSION,
                grid,
                panels,
            },
            first,
        )
    }

    /// The serialized-schema version of this layout.
    #[must_use]
    pub fn version(&self) -> u32 {
        self.version
    }

    #[must_use]
    pub fn panel(&self, id: PaneId) -> Option<&DockPanel<T>> {
        self.panels.get(&id)
    }

    #[must_use]
    pub fn panel_count(&self) -> usize {
        self.panels.len()
    }

    #[must_use]
    pub fn find_tab(&self, tab: &T) -> Option<PaneId> {
        self.panels
            .iter()
            .find(|(_, p)| p.tabs.contains(tab))
            .map(|(id, _)| *id)
    }

    /// Adds a new tab to `panel` and activates it; `false` if the tab already exists anywhere.
    pub fn add_tab(&mut self, panel: PaneId, tab: T) -> bool {
        if self.find_tab(&tab).is_some() {
            return false;
        }
        let Some(p) = self.panels.get_mut(&panel) else {
            return false;
        };
        p.tabs.push(tab.clone());
        p.active = Some(tab);
        true
    }

    /// Makes `tab` the active tab of its panel.
    pub fn activate(&mut self, tab: &T) -> bool {
        let Some(id) = self.find_tab(tab) else {
            return false;
        };
        self.panels.get_mut(&id).is_some_and(|p| {
            p.active = Some(tab.clone());
            true
        })
    }

    /// Removes `tab` from its panel, activating a neighbour, without touching the grid.
    fn take_tab(&mut self, id: PaneId, tab: &T) -> Option<usize> {
        let p = self.panels.get_mut(&id)?;
        let idx = p.tabs.iter().position(|t| t == tab)?;
        p.tabs.remove(idx);
        if p.active.as_ref() == Some(tab) {
            p.active = p
                .tabs
                .get(idx.saturating_sub(1))
                .or_else(|| p.tabs.first())
                .cloned();
        }
        Some(idx)
    }

    fn close_if_empty(&mut self, id: PaneId) {
        let empty = self.panels.get(&id).is_some_and(|p| p.tabs.is_empty());
        if empty && self.panels.len() > 1 && self.grid.close(id) {
            self.panels.remove(&id);
        }
    }

    /// Closes `tab`; an emptied pane is closed too unless it is the last pane.
    pub fn close_tab(&mut self, tab: &T) -> bool {
        let Some(id) = self.find_tab(tab) else {
            return false;
        };
        self.take_tab(id, tab);
        self.close_if_empty(id);
        true
    }

    /// Moves `tab` into panel `to` at `index` (clamped) and activates it. Reorders when `to`
    /// is the tab's current panel.
    pub fn move_tab(&mut self, tab: &T, to: PaneId, index: usize) -> bool {
        let Some(from) = self.find_tab(tab) else {
            return false;
        };
        if !self.panels.contains_key(&to) {
            return false;
        }
        self.take_tab(from, tab);
        if from != to {
            self.close_if_empty(from);
        }
        let Some(dest) = self.panels.get_mut(&to) else {
            return false;
        };
        dest.tabs.insert(index.min(dest.tabs.len()), tab.clone());
        dest.active = Some(tab.clone());
        true
    }

    /// Splits `tab` out of its panel into a new pane along `axis`. Needs a panel with 2+ tabs.
    pub fn split_with_tab(&mut self, tab: &T, axis: SplitAxis) -> Option<PaneId> {
        let from = self.find_tab(tab)?;
        if self.panels.get(&from)?.tabs.len() < 2 {
            return None;
        }
        let new = self.grid.split(from, axis)?;
        self.take_tab(from, tab);
        self.panels.insert(
            new,
            DockPanel {
                tabs: vec![tab.clone()],
                active: Some(tab.clone()),
            },
        );
        Some(new)
    }

    /// Sets the divider ratio of the split directly containing `pane` (clamped to `0.1..=0.9`).
    ///
    /// This is the write-back path for a dock-divider drag: the view resolves the drag to one of
    /// the two adjacent panes and calls this to update the model.
    pub fn resize(&mut self, pane: PaneId, ratio: f32) -> bool {
        self.grid.resize(pane, ratio)
    }

    /// Resolves every panel to a rectangle inside `bounds`.
    #[must_use]
    pub fn layout(&self, bounds: PaneRect) -> Vec<(PaneId, PaneRect)> {
        self.grid.layout(bounds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: PaneRect = PaneRect {
        x: 0.0,
        y: 0.0,
        width: 200.0,
        height: 100.0,
    };

    #[test]
    fn dock_splits_moves_reorders_and_closes_empty_panels() {
        let (mut dock, p1) = DockLayout::new(vec!["a", "b", "c"]);
        assert_eq!(dock.panel(p1).and_then(|p| p.active), Some("a"));
        assert!(!dock.add_tab(p1, "a"), "tabs are unique");
        assert!(dock.add_tab(p1, "d"));
        assert_eq!(dock.panel(p1).and_then(|p| p.active), Some("d"));

        let p2 = dock
            .split_with_tab(&"c", SplitAxis::Horizontal)
            .expect("split");
        assert_eq!((dock.panel_count(), dock.find_tab(&"c")), (2, Some(p2)));
        assert_eq!(dock.layout(B).len(), 2);

        // Reorder within a panel.
        assert!(dock.move_tab(&"d", p1, 0));
        assert_eq!(
            dock.panel(p1).map(|p| p.tabs.clone()),
            Some(vec!["d", "a", "b"])
        );

        // Moving the only tab out closes its now-empty pane.
        assert!(dock.move_tab(&"c", p1, 99));
        assert_eq!(dock.panel_count(), 1);
        assert_eq!(dock.layout(B), vec![(p1, B)]);
        assert_eq!(
            dock.panel(p1).map(|p| p.tabs.clone()),
            Some(vec!["d", "a", "b", "c"])
        );

        // Closing the active tab activates a neighbour; the last pane never closes.
        assert!(dock.activate(&"b"));
        assert!(dock.close_tab(&"b"));
        assert_eq!(dock.panel(p1).and_then(|p| p.active), Some("a"));
        for t in ["d", "a", "c"] {
            assert!(dock.close_tab(&t));
        }
        assert_eq!(
            (dock.panel_count(), dock.panel(p1).map(|p| p.tabs.len())),
            (1, Some(0))
        );
        assert!(dock.split_with_tab(&"zzz", SplitAxis::Vertical).is_none());
    }

    /// FEAT-A: a non-trivial layout round-trips through JSON unchanged, preserving panes, tab
    /// lists, active tabs, the split tree + ratios, and `next_id` (so restored splits never
    /// collide with restored ids).
    #[test]
    fn dock_round_trips_json() {
        let (mut dock, p1) = DockLayout::new(vec![
            "readme.md".to_string(),
            "main.rs".to_string(),
            "cargo.toml".to_string(),
        ]);
        let p2 = dock
            .split_with_tab(&"main.rs".to_string(), SplitAxis::Horizontal)
            .unwrap();
        dock.add_tab(p2, "lib.rs".to_string());
        dock.move_tab(&"cargo.toml".to_string(), p2, 0);
        dock.resize(p1, 0.35);
        dock.activate(&"readme.md".to_string());

        let json = serde_json::to_string(&dock).expect("encode");
        let restored: DockLayout<String> = serde_json::from_str(&json).expect("decode");
        assert_eq!(restored, dock, "decode(encode(x)) == x");
        assert_eq!(restored.version(), DockLayout::<String>::VERSION);

        // layout() is identical before and after the round-trip.
        assert_eq!(restored.layout(B), dock.layout(B));

        // Active tab and tab ordering of every panel survive.
        for (id, _) in dock.layout(B) {
            assert_eq!(restored.panel(id), dock.panel(id));
        }

        // next_id is preserved: a subsequent split on the restored layout gets a fresh id that
        // does not collide with any existing pane.
        let mut restored = restored;
        let existing: Vec<PaneId> = restored.layout(B).into_iter().map(|(id, _)| id).collect();
        let new_pane = restored
            .split_with_tab(&"lib.rs".to_string(), SplitAxis::Vertical)
            .expect("split on restored layout");
        assert!(
            !existing.contains(&new_pane),
            "restored split id must not collide"
        );
    }
}
