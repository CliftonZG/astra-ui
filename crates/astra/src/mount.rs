//! Declarative [`ViewNode`] mounting and lowering into Astra's retained style, layout,
//! render, semantics, and text-input trees.

use crate::measure::measure_view_node_with_engine;
use crate::reconcile::{
    apply_layout_modifiers, build_style, semantics_role_for, PrebuiltView, ReconcileStats,
};
use crate::AstraApp;
use astra_devtools::FrameProfile;
use astra_platform::{SemanticsNode, SemanticsState};
use astra_render::Rect;
use astra_style_layout::{Constraints, FlexDirection, LayoutNode, SelectorState};
use astra_widgets::ViewNode;

impl AstraApp {
    pub(crate) fn mount_view_node(
        &mut self,
        incoming: ViewNode,
        constraints: Constraints,
    ) -> FrameProfile {
        let root_id = self.widgets.mount(PrebuiltView(incoming));
        self.nodes.clear();
        self.last_rects.clear();
        if let Some(root) = self.widgets.root().cloned() {
            self.lower_view_node(&root, None);
        }
        self.last_reconcile = ReconcileStats {
            unchanged: 0,
            patched: 0,
            remounted: true,
        };
        self.render_frame(root_id.0, constraints)
    }

    pub(crate) fn lower_view_node(&mut self, node: &ViewNode, parent_id: Option<u64>) {
        let style = build_style(node);
        let classes = node.modifiers.style_class.iter().cloned().collect::<Vec<_>>();
        self.styles.upsert(node.id.0, classes, SelectorState::Normal, style);

        let (iw, ih) = measure_view_node_with_engine(node, &mut self.text_engine);
        let mut layout_node = match node.kind.as_str() {
            "VStack" => LayoutNode::flex(node.id.0, FlexDirection::Column, node.spacing),
            "HStack" => LayoutNode::flex(node.id.0, FlexDirection::Row, node.spacing),
            "Grid" => {
                let cols = node
                    .label
                    .as_deref()
                    .and_then(|s| s.trim().parse::<usize>().ok())
                    .unwrap_or(1)
                    .max(1);
                LayoutNode::grid(node.id.0, cols, node.spacing)
            }
            "ZStack" | "Container" | "Box" => LayoutNode::stack(node.id.0),
            _ => LayoutNode::leaf(node.id.0, iw, ih),
        };
        layout_node = apply_layout_modifiers(node, layout_node);
        layout_node.parent = parent_id;
        self.layout.insert(layout_node);
        if let Some(pid) = parent_id {
            self.layout.attach_child(pid, node.id.0);
        }

        self.semantics.upsert(SemanticsNode {
            id: node.id.0,
            role: semantics_role_for(&node.kind),
            label: node.label.clone().unwrap_or_default(),
            state: SemanticsState::default(),
            children: node.children.iter().map(|c| c.id.0).collect(),
        });

        self.render.insert(node.id.0, Rect::new(0.0, 0.0, iw, ih), None);
        self.render.set_parent(node.id.0, parent_id);
        self.render.set_clip_children(node.id.0, node.modifiers.clip);
        if let Some(op) = node.modifiers.opacity {
            self.render.set_opacity(node.id.0, op);
        }

        if matches!(node.kind.as_str(), "TextField" | "TextEditor") {
            self.text_states.entry(node.id.0).or_default();
        }
        self.nodes.insert(node.id.0, node.clone());
        for child in &node.children {
            self.lower_view_node(child, Some(node.id.0));
        }
    }
}
