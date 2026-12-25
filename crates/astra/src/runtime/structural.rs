//! Keyed structural edits preserve surviving nodes and dispose removed lifetimes.
use crate::reconcile::{collect_nodes, node_patch, PrebuiltView, ReconcileStats};
use crate::AstraApp;
use astra_devtools::FrameProfile;
use astra_style_layout::Constraints;
use astra_widgets::ViewNode;
use std::collections::BTreeMap;

impl AstraApp {
    pub(crate) fn reconcile_structure_with_offsets(
        &mut self,
        incoming: ViewNode,
        pending_lazy: Vec<crate::scroll_runtime::PendingLazyOffset>,
        constraints: Constraints,
    ) -> FrameProfile {
        let mut next = BTreeMap::new();
        collect_nodes(&incoming, &mut next);
        let removed: Vec<_> = self
            .nodes
            .keys()
            .filter(|id| !next.contains_key(id))
            .copied()
            .collect();
        for id in removed {
            self.dispose_view_node(id);
        }
        let mut stats = ReconcileStats::default();
        let mut order = Vec::new();
        self.patch_branch(&incoming, None, &mut stats, &mut order);
        assert!(
            self.render.reorder(&order),
            "retained render IDs diverged from view tree"
        );
        self.apply_lazy_pending_offsets(pending_lazy);
        self.hit_targets
            .rebuild_from_rects(&incoming, &self.last_rects);
        let root = incoming.id.0;
        self.widgets.mount(PrebuiltView(incoming));
        self.last_reconcile = stats;
        self.render_frame(root, constraints)
    }

    #[allow(dead_code)]
    pub(crate) fn reconcile_structure(
        &mut self,
        incoming: ViewNode,
        constraints: Constraints,
    ) -> FrameProfile {
        self.reconcile_structure_with_offsets(incoming, Vec::new(), constraints)
    }

    fn patch_branch(
        &mut self,
        node: &ViewNode,
        parent: Option<u64>,
        stats: &mut ReconcileStats,
        order: &mut Vec<u64>,
    ) {
        order.push(node.id.0);
        if let Some(previous) = self.nodes.get(&node.id.0) {
            if let Some(patch) = node_patch(previous, node) {
                self.apply_node_patch(node, &patch);
                stats.patched += 1;
            } else {
                stats.unchanged += 1;
            }
        } else {
            self.lower_single_node(node, parent);
        }
        for child in &node.children {
            self.patch_branch(child, Some(node.id.0), stats, order);
        }
        let children: Vec<_> = node.children.iter().map(|child| child.id.0).collect();
        assert!(
            self.layout.reorder_children(node.id.0, &children),
            "retained layout IDs diverged from view tree"
        );
    }

    fn dispose_view_node(&mut self, id: u64) {
        if let Some(node) = self.nodes.remove(&id) {
            if let Some(name) = &node.modifiers.scroll_id {
                if let (Some(position), Some(state)) = (
                    self.retained_scrolls.get_mut(name),
                    self.scroll_states.get(&id),
                ) {
                    *position = (state.offset_x, state.offset_y);
                }
            }
        }
        self.layout.remove(id);
        self.styles.remove(id);
        self.render.remove(id);
        self.semantics.remove(id);
        self.text_states.remove(&id);
        self.scroll_states.remove(&id);
        self.extent_caches.remove(&id);
        self.named_fields.retain(|_, value| *value != id);
        self.reactive_bindings.unbind(id);
        if self.dragging_text_id == Some(id) {
            self.dragging_text_id = None;
        }
        if self.dragging_split_id == Some(id) {
            self.dragging_split_id = None;
            self.split_drag_origin = None;
        }
        if self
            .dragging_tab
            .as_ref()
            .is_some_and(|d| d.tab_node_id == id)
        {
            self.dragging_tab = None;
        }
        self.hit_targets.forget(id);
    }
}
