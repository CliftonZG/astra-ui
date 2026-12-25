//! Retained property edits and placement-only movement of cached branches.
use crate::{LayoutNode, LayoutTree};

impl LayoutTree {
    /// Remove one node and detach its links. Descendants are not removed implicitly.
    pub fn remove(&mut self, id: u64) -> bool {
        let Some(node) = self.nodes.remove(&id) else {
            return false;
        };
        self.dirty_boundaries.remove(&id);
        if let Some(parent) = node.parent {
            if let Some(parent_node) = self.nodes.get_mut(&parent) {
                parent_node.children.retain(|child| *child != id);
            }
            self.bubble_dirty(parent);
        }
        for child in node.children {
            if let Some(child) = self.nodes.get_mut(&child) {
                child.parent = None;
                child.dirty = true;
            }
        }
        true
    }

    /// Reorder an exact permutation of this parent's currently attached children.
    /// Invalid input leaves the tree unchanged and returns `false`.
    pub fn reorder_children(&mut self, parent: u64, order: &[u64]) -> bool {
        let Some(node) = self.nodes.get_mut(&parent) else {
            return false;
        };
        let expected: std::collections::BTreeSet<_> = node.children.iter().copied().collect();
        let actual: std::collections::BTreeSet<_> = order.iter().copied().collect();
        if order.len() != node.children.len() || actual != expected {
            return false;
        }
        if node.children != order {
            node.children = order.to_vec();
            self.bubble_dirty(parent);
        }
        true
    }

    /// Sets the root layout direction (`true` for RTL, `false` for LTR).
    /// Marks every node dirty when toggled so cached geometry cannot stay stale.
    pub fn set_rtl(&mut self, is_rtl: bool) -> bool {
        if self.is_rtl == is_rtl {
            return false;
        }
        self.is_rtl = is_rtl;
        self.dirty_boundaries.clear();
        for node in self.nodes.values_mut() {
            node.dirty = true;
        }
        true
    }

    /// Returns the root layout direction (`true` for RTL).
    #[must_use]
    pub fn is_rtl(&self) -> bool {
        self.is_rtl
    }

    /// Resolves the effective layout direction for `id` by walking `dir_override` ancestors.
    #[must_use]
    pub fn effective_rtl(&self, id: u64) -> bool {
        let mut current = Some(id);
        while let Some(node_id) = current {
            let Some(node) = self.nodes.get(&node_id) else {
                break;
            };
            if let Some(dir) = node.dir_override {
                return dir;
            }
            current = node.parent;
        }
        self.is_rtl
    }

    /// Returns physical padding for `id` after applying its effective layout direction.
    #[must_use]
    pub fn resolved_padding(&self, id: u64) -> crate::tokens::Edges {
        let rtl = self.effective_rtl(id);
        self.nodes
            .get(&id)
            .map_or_else(Default::default, |node| node.resolved_padding(rtl))
    }

    /// Replace an existing node's layout inputs without detaching its children.
    /// Invalidates the parent too: changing a fixed-size node can move siblings.
    /// Returns `false` when the ID is not mounted.
    pub fn update(&mut self, mut node: LayoutNode) -> bool {
        let id = node.id;
        let Some(previous) = self.nodes.get_mut(&id) else {
            return false;
        };
        node.parent = previous.parent;
        node.children = std::mem::take(&mut previous.children);
        node.rect = previous.rect;
        node.cached_constraints = previous.cached_constraints;
        node.cached_rtl = previous.cached_rtl;
        node.is_relayout_boundary = previous.is_relayout_boundary;
        let parent = node.parent;
        *previous = node;
        self.bubble_dirty(id);
        if let Some(parent) = parent {
            self.bubble_dirty(parent);
        }
        true
    }

    pub(super) fn translate_subtree(&mut self, id: u64, dx: f32, dy: f32) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        node.rect.x += dx;
        node.rect.y += dy;
        let children = node.children.clone();
        for child in children {
            self.translate_subtree(child, dx, dy);
        }
    }
}
