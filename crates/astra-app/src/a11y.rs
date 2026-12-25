//! Native OS screen-reader bridge (VoiceOver on macOS, Narrator/NVDA on Windows, Orca on Linux)
//! backed by `accesskit` + `accesskit_winit` behind the `accesskit` feature flag.
//!
//! Uses `Adapter::update_if_active`, so when no assistive technology is attached this costs
//! effectively zero CPU and zero tree allocations.

use accesskit::{
    Node, NodeId, Rect as AkRect, Role, Toggled, Tree, TreeId, TreeUpdate,
};
use astra_platform::{SemanticsNode, SemanticsRole, SemanticsTree};
use std::collections::HashSet;

/// Synthetic root `NodeId` wrapping all top-level Astra semantics nodes so AccessKit's
/// single-root tree invariant always holds even for multi-pane or fragment layouts.
pub const ROOT_NODE_ID: NodeId = NodeId(0);

/// Maps an Astra [`SemanticsRole`] to its platform-native [`accesskit::Role`].
#[must_use]
pub const fn map_role(role: SemanticsRole) -> Role {
    match role {
        SemanticsRole::Window => Role::Window,
        SemanticsRole::Group => Role::GenericContainer,
        SemanticsRole::Text => Role::Label,
        SemanticsRole::Button => Role::Button,
        SemanticsRole::TextField => Role::TextInput,
        SemanticsRole::Checkbox => Role::CheckBox,
        SemanticsRole::Switch => Role::Switch,
        SemanticsRole::Slider => Role::Slider,
        SemanticsRole::List => Role::List,
        SemanticsRole::ListItem => Role::ListItem,
        SemanticsRole::Link => Role::Link,
        SemanticsRole::Dialog => Role::Dialog,
        SemanticsRole::Splitter => Role::Splitter,
        SemanticsRole::Tab => Role::Tab,
        SemanticsRole::TabList => Role::TabList,
    }
}

/// Converts a single [`SemanticsNode`] into an [`accesskit::Node`].
#[must_use]
pub fn convert_node(src: &SemanticsNode, valid_ids: &HashSet<u64>) -> Node {
    let mut node = Node::new(map_role(src.role));
    if !src.label.is_empty() {
        node.set_label(src.label.clone());
    }
    if let Some(val) = src.state.value.as_ref() {
        node.set_value(val.clone());
    }
    if src.state.disabled {
        node.set_disabled();
    }
    if let Some(checked) = src.state.checked {
        node.set_toggled(if checked {
            Toggled::True
        } else {
            Toggled::False
        });
    }
    if let Some(selected) = src.state.selected {
        node.set_selected(selected);
    }
    if let Some([x, y, w, h]) = src.bounds {
        node.set_bounds(AkRect {
            x0: f64::from(x),
            y0: f64::from(y),
            x1: f64::from(x.saturating_add(w.max(0))),
            y1: f64::from(y.saturating_add(h.max(0))),
        });
    }
    let children: Vec<NodeId> = src
        .children
        .iter()
        .copied()
        .filter(|id| *id != 0 && valid_ids.contains(id))
        .map(NodeId)
        .collect();
    if !children.is_empty() {
        node.set_children(children);
    }
    node
}

/// Builds a complete, single-rooted [`accesskit::TreeUpdate`] snapshot from `tree`.
#[must_use]
pub fn build_tree_update(
    tree: &SemanticsTree,
    window_title: &str,
    focused_id: Option<u64>,
) -> TreeUpdate {
    let valid_ids: HashSet<u64> = tree
        .iter()
        .map(|(&id, _)| id)
        .filter(|&id| id != 0)
        .collect();
    let mut referenced = HashSet::new();
    for (_, node) in tree.iter() {
        for &cid in &node.children {
            if valid_ids.contains(&cid) {
                referenced.insert(cid);
            }
        }
    }

    let mut nodes = Vec::with_capacity(valid_ids.len() + 1);
    let mut root_children = Vec::new();
    for (&id, src) in tree.iter() {
        if id == 0 {
            continue;
        }
        if !referenced.contains(&id) {
            root_children.push(NodeId(id));
        }
        nodes.push((NodeId(id), convert_node(src, &valid_ids)));
    }

    let mut root = Node::new(Role::Window);
    if !window_title.is_empty() {
        root.set_label(window_title.to_owned());
    }
    root.set_children(root_children);
    nodes.insert(0, (ROOT_NODE_ID, root));

    let focus = focused_id
        .filter(|id| valid_ids.contains(id))
        .map_or(ROOT_NODE_ID, NodeId);

    TreeUpdate {
        nodes,
        tree: Some(Tree::new(ROOT_NODE_ID)),
        tree_id: TreeId::ROOT,
        focus,
    }
}

/// Wraps `accesskit_winit::Adapter` and pushes incremental snapshots when a screen reader is active.
pub struct A11yBridge {
    adapter: accesskit_winit::Adapter,
}

impl A11yBridge {
    /// Creates an inactive AccessKit adapter attached to `window` using direct handlers
    /// (zero extra event-loop proxy types required on the host).
    pub fn new(
        event_loop: &winit::event_loop::ActiveEventLoop,
        window: &winit::window::Window,
        initial_title: String,
    ) -> Self {
        struct NoopAction;
        impl accesskit::ActionHandler for NoopAction {
            fn do_action(&mut self, _request: accesskit::ActionRequest) {}
        }
        struct SimpleActivation(String);
        impl accesskit::ActivationHandler for SimpleActivation {
            fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
                let mut root = Node::new(Role::Window);
                if !self.0.is_empty() {
                    root.set_label(self.0.clone());
                }
                Some(TreeUpdate {
                    nodes: vec![(ROOT_NODE_ID, root)],
                    tree: Some(Tree::new(ROOT_NODE_ID)),
                    tree_id: TreeId::ROOT,
                    focus: ROOT_NODE_ID,
                })
            }
        }
        struct NoopDeactivation;
        impl accesskit::DeactivationHandler for NoopDeactivation {
            fn deactivate_accessibility(&mut self) {}
        }
        let adapter = accesskit_winit::Adapter::with_direct_handlers(
            event_loop,
            window,
            SimpleActivation(initial_title),
            NoopAction,
            NoopDeactivation,
        );
        Self { adapter }
    }

    /// Forwards window events to AccessKit so OS focus and activation stay in sync.
    pub fn process_event(
        &mut self,
        window: &winit::window::Window,
        event: &winit::event::WindowEvent,
    ) {
        self.adapter.process_event(window, event);
    }

    /// Updates the native accessibility tree only if a screen reader is currently active.
    pub fn sync_if_active(
        &mut self,
        tree: &SemanticsTree,
        window_title: &str,
        focused_id: Option<u64>,
    ) {
        self.adapter
            .update_if_active(|| build_tree_update(tree, window_title, focused_id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_platform::SemanticsState;

    #[test]
    fn build_tree_update_creates_single_root_and_maps_state_and_bounds() {
        let mut tree = SemanticsTree::new();
        tree.upsert(SemanticsNode {
            id: 1,
            role: SemanticsRole::Group,
            label: "Panel".into(),
            state: SemanticsState::default(),
            children: vec![2, 999],
            bounds: Some([0, 0, 400, 300]),
        });
        tree.upsert(SemanticsNode {
            id: 2,
            role: SemanticsRole::TextField,
            label: "Query".into(),
            state: SemanticsState {
                focused: true,
                disabled: false,
                checked: None,
                selected: None,
                value: Some("hello".into()),
            },
            children: vec![],
            bounds: Some([10, 20, 200, 36]),
        });

        let update = build_tree_update(&tree, "Astra Test", Some(2));
        assert_eq!(update.focus, NodeId(2));
        assert_eq!(update.nodes.len(), 3);
        let root = &update.nodes[0].1;
        assert_eq!(root.role(), Role::Window);
        assert_eq!(root.children(), &[NodeId(1)]);

        let field = update
            .nodes
            .iter()
            .find(|(id, _)| *id == NodeId(2))
            .map(|(_, n)| n)
            .expect("field node");
        assert_eq!(field.role(), Role::TextInput);
        assert_eq!(field.label(), Some("Query"));
        assert_eq!(field.value(), Some("hello"));
        assert_eq!(
            field.bounds(),
            Some(AkRect {
                x0: 10.0,
                y0: 20.0,
                x1: 210.0,
                y1: 56.0,
            })
        );
    }
}
