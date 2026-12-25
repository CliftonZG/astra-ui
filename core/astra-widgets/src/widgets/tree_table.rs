//! Virtualized hierarchical tree-table model inspired by Vizia's `virtual_tree_table`.
//!
//! Flattens expandable parent/child nodes into a visible row index for `O(1)` viewport windowing.

use crate::shared_string::SharedString;
use crate::virtual_list::{VirtualListModel, VirtualRange};
use std::collections::BTreeSet;

/// Single hierarchical row inside a [`VirtualTreeTableModel`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeTableRow {
    pub id: u64,
    pub label: SharedString,
    pub cells: Vec<SharedString>,
    pub children: Vec<TreeTableRow>,
}

/// Flattened visible row descriptor produced by [`VirtualTreeTableModel::flatten`] and
/// windowed with [`VirtualTreeTableModel::visible_range`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatTreeRow {
    pub id: u64,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
    pub label: SharedString,
    pub cells: Vec<SharedString>,
}

/// Stateful expandable tree-table model with cached flattened rows for O(1) viewport windowing.
#[derive(Debug, Clone, Default)]
pub struct VirtualTreeTableModel {
    roots: Vec<TreeTableRow>,
    expanded: BTreeSet<u64>,
    flat_cache: Vec<FlatTreeRow>,
    pub row_height: u32,
}

impl VirtualTreeTableModel {
    #[must_use]
    pub fn new(roots: Vec<TreeTableRow>, row_height: u32) -> Self {
        let mut model = Self {
            roots,
            expanded: BTreeSet::new(),
            flat_cache: Vec::new(),
            row_height: row_height.max(1),
        };
        model.rebuild_flat_cache();
        model
    }

    /// Replaces the tree roots while preserving currently expanded IDs, rebuilding the flat cache once.
    pub fn set_roots(&mut self, roots: Vec<TreeTableRow>) {
        self.roots = roots;
        self.rebuild_flat_cache();
    }

    pub fn toggle_expand(&mut self, id: u64) -> bool {
        let now_expanded = if !self.expanded.remove(&id) {
            self.expanded.insert(id);
            true
        } else {
            false
        };
        self.rebuild_flat_cache();
        now_expanded
    }

    /// Expands `id` if not already expanded; returns `true` if state changed.
    pub fn expand(&mut self, id: u64) -> bool {
        if self.expanded.insert(id) {
            self.rebuild_flat_cache();
            true
        } else {
            false
        }
    }

    /// Collapses `id` if currently expanded; returns `true` if state changed.
    pub fn collapse(&mut self, id: u64) -> bool {
        if self.expanded.remove(&id) {
            self.rebuild_flat_cache();
            true
        } else {
            false
        }
    }

    /// Expands every branch node in the tree.
    pub fn expand_all(&mut self) {
        fn collect(nodes: &[TreeTableRow], out: &mut BTreeSet<u64>) {
            for n in nodes {
                if !n.children.is_empty() {
                    out.insert(n.id);
                    collect(&n.children, out);
                }
            }
        }
        collect(&self.roots, &mut self.expanded);
        self.rebuild_flat_cache();
    }

    /// Collapses every branch node in the tree.
    pub fn collapse_all(&mut self) {
        if !self.expanded.is_empty() {
            self.expanded.clear();
            self.rebuild_flat_cache();
        }
    }

    #[must_use]
    pub fn is_expanded(&self, id: u64) -> bool {
        self.expanded.contains(&id)
    }

    /// Returns a zero-allocation O(1) borrow of all currently visible (expanded) rows.
    #[must_use]
    pub fn visible_rows(&self) -> &[FlatTreeRow] {
        &self.flat_cache
    }

    /// Returns the O(1) count of currently visible (expanded) rows.
    #[must_use]
    pub fn visible_len(&self) -> usize {
        self.flat_cache.len()
    }

    /// Returns a cloned `Vec` of currently visible (expanded) rows (cached; no tree walk).
    #[must_use]
    pub fn flatten(&self) -> Vec<FlatTreeRow> {
        self.flat_cache.clone()
    }

    fn rebuild_flat_cache(&mut self) {
        self.flat_cache.clear();
        let mut out = Vec::new();
        for node in &self.roots {
            self.push_node(node, 0, &mut out);
        }
        self.flat_cache = out;
    }

    fn push_node(&self, node: &TreeTableRow, depth: usize, out: &mut Vec<FlatTreeRow>) {
        let has_children = !node.children.is_empty();
        let expanded = has_children && self.expanded.contains(&node.id);
        out.push(FlatTreeRow {
            id: node.id,
            depth,
            has_children,
            expanded,
            label: node.label.clone(),
            cells: node.cells.clone(),
        });
        if expanded {
            for child in &node.children {
                self.push_node(child, depth + 1, out);
            }
        }
    }

    /// Computes the `O(1)` virtualized row range for `(scroll_y, viewport_h)` from the cached flat list.
    #[must_use]
    pub fn visible_range(&self, scroll_y: u32, viewport_h: u32, overscan: usize) -> VirtualRange {
        VirtualListModel::new(self.flat_cache.len(), self.row_height, overscan)
            .visible_range(scroll_y, viewport_h)
    }

    /// Returns both the `O(1)` [`VirtualRange`] and the exact borrowed visible row slice.
    #[must_use]
    pub fn visible_slice(
        &self,
        scroll_y: u32,
        viewport_h: u32,
        overscan: usize,
    ) -> (VirtualRange, &[FlatTreeRow]) {
        let range = self.visible_range(scroll_y, viewport_h, overscan);
        let slice = self
            .flat_cache
            .get(range.start..range.end)
            .unwrap_or(&[]);
        (range, slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_table_expands_collapses_and_virtualizes_rows() {
        let roots = vec![TreeTableRow {
            id: 1,
            label: "src".into(),
            cells: vec!["folder".into()],
            children: vec![
                TreeTableRow {
                    id: 2,
                    label: "main.rs".into(),
                    cells: vec!["file".into()],
                    children: vec![],
                },
                TreeTableRow {
                    id: 3,
                    label: "lib.rs".into(),
                    cells: vec!["file".into()],
                    children: vec![],
                },
            ],
        }];
        let mut model = VirtualTreeTableModel::new(roots, 24);
        assert_eq!(model.visible_len(), 1);
        assert_eq!(model.visible_rows().len(), 1);
        assert!(model.toggle_expand(1));
        let (range, slice) = model.visible_slice(0, 240, 2);
        assert_eq!((range.start, range.end, slice.len()), (0, 3, 3));
        assert_eq!(slice[1].depth, 1);
        model.collapse_all();
        assert_eq!(model.visible_len(), 1);
        model.expand_all();
        assert_eq!(model.visible_len(), 3);
    }
}
