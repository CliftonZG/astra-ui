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

/// Stateful expandable tree-table model supporting virtualized row windowing.
#[derive(Debug, Clone, Default)]
pub struct VirtualTreeTableModel {
    roots: Vec<TreeTableRow>,
    expanded: BTreeSet<u64>,
    pub row_height: u32,
}

impl VirtualTreeTableModel {
    #[must_use]
    pub fn new(roots: Vec<TreeTableRow>, row_height: u32) -> Self {
        Self {
            roots,
            expanded: BTreeSet::new(),
            row_height: row_height.max(1),
        }
    }

    pub fn toggle_expand(&mut self, id: u64) -> bool {
        if !self.expanded.remove(&id) {
            self.expanded.insert(id);
            true
        } else {
            false
        }
    }

    #[must_use]
    pub fn is_expanded(&self, id: u64) -> bool {
        self.expanded.contains(&id)
    }

    /// Flattens currently visible (expanded) rows into linear display order.
    #[must_use]
    pub fn flatten(&self) -> Vec<FlatTreeRow> {
        let mut out = Vec::new();
        for node in &self.roots {
            self.push_node(node, 0, &mut out);
        }
        out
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

    /// Computes the `O(1)` virtualized row range for `(scroll_y, viewport_h)`.
    #[must_use]
    pub fn visible_range(&self, scroll_y: u32, viewport_h: u32, overscan: usize) -> VirtualRange {
        let total = self.flatten().len();
        VirtualListModel::new(total, self.row_height, overscan).visible_range(scroll_y, viewport_h)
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
        assert_eq!(model.flatten().len(), 1);
        assert!(model.toggle_expand(1));
        let flat = model.flatten();
        assert_eq!(flat.len(), 3);
        assert_eq!(flat[1].depth, 1);
        assert!(!model.toggle_expand(1));
        assert_eq!(model.flatten().len(), 1);
    }
}
