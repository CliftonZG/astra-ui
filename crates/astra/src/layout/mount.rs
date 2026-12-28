//! Declarative [`ViewNode`] mounting and lowering into Astra's retained style, layout,
//! render, semantics, and text-input trees.

use crate::measure::measure_view_node_with_env;
use crate::reconcile::{
    build_layout, build_style, parse_dir_override, semantics_label_for_node,
    semantics_role_for_node, ReconcileStats,
};
use crate::AstraApp;
use astra_devtools::FrameProfile;
use astra_platform::{SemanticsNode, SemanticsState};
use astra_render::Rect;
use astra_style_layout::{Constraints, SelectorState};
use astra_widgets::ViewNode;

impl AstraApp {
    pub(crate) fn mount_view_node(
        &mut self,
        incoming: ViewNode,
        constraints: Constraints,
    ) -> FrameProfile {
        validate_view(&incoming);
        self.mount_view_node_validated(incoming, constraints)
    }

    pub(crate) fn mount_view_node_validated(
        &mut self,
        mut incoming: ViewNode,
        constraints: Constraints,
    ) -> FrameProfile {
        let pending_lazy = crate::scroll_runtime::extract_lazy_pending_offsets(&mut incoming);
        stamp_optical_icon_font_sizes(&mut incoming);
        let fields = self.take_named_fields();
        let scrolls = self.take_named_scrolls();
        self.text_states.clear();
        let root_id = incoming.id;
        let prev_hovered = self.hit_targets.hovered_id();
        // A full mount reuses positional IDs. Drop removed siblings and their cached paint.
        if !self.nodes.is_empty() {
            self.render.clear();
            self.layout.clear();
            self.styles.clear();
            self.semantics = astra_platform::SemanticsTree::new();
            self.hit_targets.clear();
            self.extent_caches.clear();
            self.interaction.clear_drags();
            self.control_states.clear();
            self.canvas_painters.clear();
            self.hovered_scrollbar = None;
            self.dragging_scrollbar = None;
            self.reactive_bindings.clear();
        }
        // Drain newly staged `canvas_view` painters AFTER clearing the previous mount's map.
        let staged_canvases = crate::ui_widgets::canvas_paint::drain_staged_painters();
        if !staged_canvases.is_empty() {
            self.canvas_painters.extend(staged_canvases);
        }
        let root_rtl = self.resource_env.is_rtl();
        self.layout.set_rtl(root_rtl);
        self.last_root_rtl = root_rtl;
        self.last_resource_key = self.resource_env.cache_key();
        self.nodes.clear();
        self.last_rects.clear();
        self.has_scroll_views = false;
        self.lower_view_node(&incoming, None);
        if let Some(hid) = prev_hovered.filter(|id| self.nodes.contains_key(id)) {
            self.hit_targets.restore_hovered(Some(hid));
        }
        self.widgets.mount_validated(incoming);
        self.restore_named_fields(fields);
        self.restore_named_scrolls(scrolls);
        self.apply_lazy_pending_offsets(pending_lazy);
        self.last_reconcile = ReconcileStats {
            unchanged: 0,
            patched: 0,
            remounted: true,
        };
        self.compose_dirty = true;
        self.render_frame(root_id.0, constraints)
    }

    pub(crate) fn lower_view_node(&mut self, node: &ViewNode, parent_id: Option<u64>) {
        self.lower_single_node(node, parent_id);
        for child in &node.children {
            self.lower_view_node(child, Some(node.id.0));
        }
    }

    pub(crate) fn lower_single_node(&mut self, node: &ViewNode, parent_id: Option<u64>) {
        let style = build_style(node);
        let classes = node
            .modifiers
            .style_class
            .iter()
            .cloned()
            .collect::<Vec<_>>();
        self.styles
            .upsert(node.id.0, classes, SelectorState::Normal, style);

        let parent_rtl = parent_id.map_or_else(
            || self.layout.is_rtl(),
            |pid| self.layout.effective_rtl(pid),
        );
        let is_rtl = parse_dir_override(node.modifiers.layout_direction).unwrap_or(parent_rtl);
        let (iw, ih) =
            measure_view_node_with_env(node, &mut self.text_engine, &self.resource_env, is_rtl);
        let mut layout_node = build_layout(node, (iw, ih));
        layout_node.parent = parent_id;
        self.layout.insert(layout_node);
        if let Some(pid) = parent_id {
            self.layout.attach_child_unique(pid, node.id.0);
        }

        self.semantics.upsert(SemanticsNode {
            id: node.id.0,
            role: semantics_role_for_node(node),
            label: semantics_label_for_node(node, &self.resource_env),
            state: crate::reconcile::semantics_state_for(node, SemanticsState::default()),
            children: node.children.iter().map(|c| c.id.0).collect(),
            bounds: None,
        });

        self.render
            .insert(node.id.0, Rect::new(0.0, 0.0, iw, ih), None);
        self.render.set_parent(node.id.0, parent_id);
        self.render
            .set_clip_children(node.id.0, node.modifiers.clip);
        if let Some(op) = node.modifiers.opacity {
            self.render.set_opacity(node.id.0, op);
        }

        let kind = node.typed_kind();
        if kind.is_text_input() {
            if let Some(name) = &node.modifiers.field_id {
                let previous = self.named_fields.insert(name.clone(), node.id.0);
                assert!(previous.is_none(), "duplicate field_id: {name}");
            }
            self.text_states.entry(node.id.0).or_default();
        }
        if kind.is_scroll_container() {
            self.has_scroll_views = true;
        }
        if let Some(name) = &node.modifiers.scroll_id {
            if let Some(&(x, y)) = self.retained_scrolls.get(name) {
                let state = self.scroll_states.entry(node.id.0).or_default();
                state.offset_x = x;
                state.offset_y = y;
            }
        }
        if let Some(cs) = node.typed_state() {
            self.control_states.insert(node.id.0, cs);
        }
        self.nodes.insert(node.id.0, clone_for_map(node));
    }
}

/// Stamps the paired sibling `Text` font size onto `Icon` children inside `HStack` rows so the
/// painter shifts them onto the font's real cap-height midline while standalone icons remain
/// geometrically centered.
pub(crate) fn stamp_optical_icon_font_sizes(node: &mut ViewNode) {
    use astra_widgets::WidgetKind as K;
    if node.typed_kind() == K::HStack {
        let text_size = node
            .children
            .iter()
            .find(|c| c.typed_kind() == K::Text)
            .map(|t| t.modifiers.font_size.unwrap_or(14.0).max(8.0));
        if let Some(ts) = text_size {
            for child in &mut node.children {
                if child.typed_kind() == K::Icon && child.modifiers.font_size.is_none() {
                    child.modifiers.font_size = Some(ts);
                }
            }
        }
    }
    for child in &mut node.children {
        stamp_optical_icon_font_sizes(child);
    }
}

/// Copies `node` into the flat `AstraApp::nodes` lookup map without recursively cloning deep
/// child subtrees (which are already retained in `self.widgets`). Dock and SplitPane nodes keep
/// their direct children so divider/tab queries continue to work without extra indirection.
pub(crate) fn clone_for_map(node: &ViewNode) -> ViewNode {
    use astra_widgets::WidgetKind as K;
    let children = if matches!(
        node.typed_kind(),
        K::Dock | K::DockPane | K::DockTabBar | K::SplitPane
    ) {
        node.children.clone()
    } else {
        node.children
            .iter()
            .map(|c| ViewNode {
                id: c.id,
                kind: String::new(),
                label: None,
                spacing: 0.0,
                modifiers: Default::default(),
                children: Vec::new(),
            })
            .collect()
    };
    ViewNode {
        id: node.id,
        kind: node.kind.clone(),
        label: node.label.clone(),
        spacing: node.spacing,
        modifiers: node.modifiers.clone(),
        children,
    }
}

pub(crate) fn validate_view(root: &ViewNode) {
    root.validate_keys();
    fn names(
        node: &ViewNode,
        fields: &mut std::collections::BTreeSet<String>,
        scrolls: &mut std::collections::BTreeSet<String>,
    ) {
        if node.typed_kind().is_text_input() {
            if let Some(name) = &node.modifiers.field_id {
                assert!(fields.insert(name.clone()), "duplicate field_id: {name}");
            }
        }
        if let Some(name) = &node.modifiers.scroll_id {
            assert!(scrolls.insert(name.clone()), "duplicate scroll_id: {name}");
        }
        for child in &node.children {
            names(child, fields, scrolls);
        }
    }
    names(root, &mut Default::default(), &mut Default::default());
}
