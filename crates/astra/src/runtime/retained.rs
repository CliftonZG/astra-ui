//! Incremental property updates shared by same-topology and keyed structural edits.
use crate::measure::measure_view_node_with_env;
use crate::reconcile::{
    build_layout, build_style, diff_same_topology, parse_dir_override, semantics_label_for_node,
    semantics_role_for_node, NodePatch, ReconcileStats,
};
use crate::AstraApp;
use astra_devtools::FrameProfile;
use astra_platform::SemanticsNode;
use astra_style_layout::{Constraints, SelectorState};
use astra_widgets::{View, ViewNode};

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
        crate::mount::stamp_optical_icon_font_sizes(&mut incoming);
        let mut patches = Vec::new();
        let Some(unchanged) = diff_same_topology(&incoming, &self.nodes, &mut patches) else {
            return if keyed {
                let staged = crate::ui_widgets::canvas_paint::drain_staged_painters();
                if !staged.is_empty() {
                    self.canvas_painters.extend(staged);
                }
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
        let staged = crate::ui_widgets::canvas_paint::drain_staged_painters();
        if !staged.is_empty() {
            self.canvas_painters.extend(staged);
        }
        let root_id = incoming.id.0;
        let mut hit_targets_dirty = false;
        if !patches.is_empty() {
            let mut wanted = crate::runtime::id_map::IdMap::default();
            wanted.reserve(patches.len());
            for patch in &patches {
                wanted.insert(patch.id, None);
            }
            collect_selected_nodes(&incoming, &mut wanted);
            for patch in &patches {
                let node = wanted[&patch.id];
                let Some(node) = node else {
                    continue;
                };
                if !hit_targets_dirty && node_hit_target_changed(self.nodes.get(&patch.id), node, patch) {
                    hit_targets_dirty = true;
                }
                self.apply_node_patch(node, patch);
            }
        }
        self.apply_lazy_pending_offsets(pending_lazy);
        self.last_reconcile = ReconcileStats {
            unchanged,
            patched: patches.len(),
            remounted: false,
        };
        if !patches.is_empty() {
            if hit_targets_dirty {
                self.hit_targets
                    .rebuild_from_rects(&incoming, &self.last_rects);
            }
            self.widgets.mount_validated(incoming);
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

fn collect_selected_nodes<'a>(
    node: &'a ViewNode,
    wanted: &mut crate::runtime::id_map::IdMap<Option<&'a ViewNode>>,
) {
    if let Some(slot) = wanted.get_mut(&node.id.0) {
        *slot = Some(node);
    }
    for child in &node.children {
        collect_selected_nodes(child, wanted);
    }
}

fn node_hit_target_changed(prev: Option<&ViewNode>, next: &ViewNode, patch: &NodePatch) -> bool {
    if patch.layout_changed {
        return true;
    }
    let Some(prev) = prev else {
        return true;
    };
    let (pm, nm) = (&prev.modifiers, &next.modifiers);
    pm.clip != nm.clip
        || pm.on_click != nm.on_click
        || pm.on_hover != nm.on_hover
        || pm.on_right_click != nm.on_right_click
        || pm.on_middle_click != nm.on_middle_click
        || pm.on_double_click != nm.on_double_click
        || pm.cursor != nm.cursor
        || pm.role != nm.role
        || pm.enabled != nm.enabled
}
