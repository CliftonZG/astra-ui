//! Removal damage and composition order for structurally edited view trees.
use crate::RenderTree;
use std::collections::BTreeSet;

impl RenderTree {
    /// Release one cached display list and queue erase damage for its former area.
    /// Descendants must be removed separately by the tree owner.
    pub fn remove(&mut self, id: u64) -> bool {
        let Some(node) = self.nodes.remove(&id) else {
            return false;
        };
        let bounds = node
            .prev_visible_bounds
            .unwrap_or(node.bounds)
            .union(node.prev_bounds);
        self.removed.push((id, node.layer, bounds));
        self.order.retain(|node| *node != id);
        true
    }

    /// Replace composition order with an exact permutation of the retained IDs.
    /// Invalid input leaves the tree unchanged. Changed positions invalidate paint
    /// so a retained backend cannot incorrectly skip presentation of a z-order edit.
    pub fn reorder(&mut self, order: &[u64]) -> bool {
        let actual: BTreeSet<_> = order.iter().copied().collect();
        if order.len() != self.nodes.len()
            || actual.len() != order.len()
            || actual.iter().any(|id| !self.nodes.contains_key(id))
        {
            return false;
        }
        for (index, &id) in order.iter().enumerate() {
            if self.order.get(index) != Some(&id) {
                self.mark_paint_dirty(id);
            }
        }
        if self.order != order {
            self.order = order.to_vec();
        }
        true
    }
}
