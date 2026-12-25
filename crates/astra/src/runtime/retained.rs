//! Incremental property updates shared by same-topology and keyed structural edits.
use crate::measure::measure_view_node_with_env;
use crate::reconcile::{
    build_layout, build_style, collect_nodes, diff_same_topology, parse_dir_override,
    semantics_label_for_node, semantics_role_for_node, NodePatch, PrebuiltView, ReconcileStats,
};
use crate::AstraApp;
use astra_devtools::FrameProfile;
use astra_platform::SemanticsNode;
use astra_style_layout::{Constraints, SelectorState};
use astra_widgets::{View, ViewNode};
use std::collections::BTreeMap;

impl AstraApp {
    /// Patch changed properties in place. Keyed trees also retain compatible nodes
    /// through insertion, removal and reorder; unkeyed structural edits remount.
    pub fn reconcile_and_render(
        &mut self,
        view: impl View,
        constraints: Constraints,
    ) -> FrameProfile {
        let mut next = 1;
        let mut incoming = view.into_node(&mut next);
        crate::mount::validate_view(&incoming);
        if self.nodes.is_empty() {
            return self.mount_view_node_validated(incoming, constraints);
        }
        let keyed = incoming.has_keys() || self.widgets.root().is_some_and(ViewNode::has_keys);
        if keyed {
            self.widgets.assign_retained_ids(&mut incoming);
        }
        let pending_lazy = crate::scroll_runtime::extract_lazy_pending_offsets(&mut incoming);
        let mut patches = Vec::new();
        let Some(unchanged) = diff_same_topology(&incoming, &self.nodes, &mut patches) else {
            return if keyed {
                self.reconcile_structure_with_offsets(incoming, pending_lazy, constraints)
            } else {
                let profile = self.mount_view_node_validated(incoming, constraints);
                if !pending_lazy.is_empty() {
                    self.apply_lazy_pending_offsets(pending_lazy);
                    if let Some(root) = self.widgets.root().map(|r| r.id.0) {
                        return self.render_frame(root, constraints);
                    }
                }
                profile
            };
        };
        let root_id = incoming.id.0;
        let mut nodes = BTreeMap::new();
        collect_nodes(&incoming, &mut nodes);
        for patch in &patches {
            self.apply_node_patch(nodes[&patch.id], patch);
        }
        self.apply_lazy_pending_offsets(pending_lazy);
        self.last_reconcile = ReconcileStats {
            unchanged,
            patched: patches.len(),
            remounted: false,
        };
        if !patches.is_empty() {
            self.hit_targets
                .rebuild_from_rects(&incoming, &self.last_rects);
            self.widgets.mount(PrebuiltView(incoming));
        }
        self.render_frame(root_id, constraints)
    }

    pub(crate) fn apply_node_patch(&mut self, node: &ViewNode, patch: &NodePatch) {
        let dir_changed = self
            .nodes
            .get(&node.id.0)
            .is_some_and(|prev| prev.modifiers.layout_direction != node.modifiers.layout_direction);
        if patch.style_changed {
            let classes = node.modifiers.style_class.iter().cloned().collect();
            self.styles
                .upsert(node.id.0, classes, SelectorState::Normal, build_style(node));
        }
        if patch.layout_changed {
            let is_rtl = parse_dir_override(node.modifiers.layout_direction)
                .unwrap_or_else(|| self.layout.effective_rtl(node.id.0));
            let intrinsic =
                measure_view_node_with_env(node, &mut self.text_engine, &self.resource_env, is_rtl);
            self.layout.update(build_layout(node, intrinsic));
        }
        if patch.semantics_changed {
            let (state, bounds) = self
                .semantics
                .get(node.id.0)
                .map(|previous| (previous.state.clone(), previous.bounds))
                .unwrap_or_default();
            let state = crate::reconcile::semantics_state_for(node, state);
            self.semantics.upsert(SemanticsNode {
                id: node.id.0,
                role: semantics_role_for_node(node),
                label: semantics_label_for_node(node, &self.resource_env),
                state,
                children: node.children.iter().map(|child| child.id.0).collect(),
                bounds,
            });
        }
        if patch.paint_changed {
            self.render
                .set_clip_children(node.id.0, node.modifiers.clip);
            self.render
                .set_opacity(node.id.0, node.modifiers.opacity.unwrap_or(1.));
            self.render.mark_paint_dirty(node.id.0);
        }
        if dir_changed {
            self.mark_subtree_paint_dirty(node);
        }
        self.nodes.insert(node.id.0, crate::mount::clone_for_map(node));
    }

    fn mark_subtree_paint_dirty(&mut self, node: &ViewNode) {
        self.render.mark_paint_dirty(node.id.0);
        for child in &node.children {
            self.mark_subtree_paint_dirty(child);
        }
    }
}
