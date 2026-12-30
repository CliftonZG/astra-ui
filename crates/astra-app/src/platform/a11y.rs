//! Native OS screen-reader bridge (VoiceOver on macOS, Narrator/NVDA on Windows, Orca on Linux)
//! backed by `accesskit` + `accesskit_winit` behind the `accesskit` feature flag.
//!
//! Uses `Adapter::update_if_active`, so when no assistive technology is attached this costs
//! effectively zero CPU and zero tree allocations.

use accesskit::{
    Action, ActionData, ActionRequest, Node, NodeId, Rect as AkRect, Role, Toggled, Tree, TreeId,
    TreeUpdate,
};
use astra::{events::EventOutcome, AstraApp};
use astra_platform::{AccessibilityAction, SemanticsNode, SemanticsRole, SemanticsTree};
use std::collections::HashSet;
use std::sync::mpsc;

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
    if src.role == SemanticsRole::Text {
        // Static labels expose their text via Value. AT-SPI derives the name from it.
        node.set_value(src.label.clone());
    } else if !src.label.is_empty() {
        node.set_label(src.label.clone());
    }
    if let Some(val) = src.state.value.as_ref() {
        node.set_value(val.clone());
        if matches!(src.role, SemanticsRole::Slider | SemanticsRole::Splitter) {
            if let Ok(number) = val.parse::<f64>() {
                node.set_numeric_value(number);
                if src.role == SemanticsRole::Slider {
                    node.set_min_numeric_value(0.);
                    node.set_max_numeric_value(1.);
                    node.set_numeric_value_step(0.05);
                    if !src.state.disabled {
                        node.add_action(Action::SetValue);
                    }
                }
            }
        }
    }
    if src.state.disabled {
        node.set_disabled();
    } else {
        match src.role {
            SemanticsRole::Button
            | SemanticsRole::Switch
            | SemanticsRole::Checkbox
            | SemanticsRole::Link
            | SemanticsRole::Tab => {
                node.add_action(Action::Focus);
                node.add_action(Action::Click);
            }
            SemanticsRole::Slider | SemanticsRole::Splitter => {
                node.add_action(Action::Focus);
                node.add_action(Action::Increment);
                node.add_action(Action::Decrement);
            }
            SemanticsRole::TextField => node.add_action(Action::Focus),
            SemanticsRole::List => {
                node.add_action(Action::ScrollDown);
                node.add_action(Action::ScrollUp);
            }
            _ => {}
        }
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
    actions: mpsc::Receiver<ActionRequest>,
    scale: f64,
}

struct ActionQueue(mpsc::Sender<ActionRequest>);

impl accesskit::ActionHandler for ActionQueue {
    fn do_action(&mut self, request: ActionRequest) {
        if request.target_tree == TreeId::ROOT && self.0.send(request).is_ok() {
            crate::wake();
        }
    }
}

pub(crate) fn dispatch_request(app: &mut AstraApp, request: ActionRequest) -> EventOutcome {
    let id = request.target_node.0;
    let action = match request.action {
        Action::Focus => AccessibilityAction::Focus,
        Action::Click => AccessibilityAction::Press,
        Action::Increment => AccessibilityAction::Increment,
        Action::Decrement => AccessibilityAction::Decrement,
        Action::ScrollDown | Action::ScrollRight => AccessibilityAction::ScrollForward,
        Action::ScrollUp | Action::ScrollLeft => AccessibilityAction::ScrollBackward,
        Action::SetValue => {
            let Some(ActionData::NumericValue(value)) = request.data else {
                return EventOutcome::default();
            };
            return app
                .set_slider_fraction(id, value as f32)
                .unwrap_or_default();
        }
        _ => return EventOutcome::default(),
    };
    app.dispatch_accessibility_action(id, action)
}

impl A11yBridge {
    /// Creates an inactive AccessKit adapter attached to `window` using direct handlers
    /// (zero extra event-loop proxy types required on the host).
    pub fn new(
        event_loop: &winit::event_loop::ActiveEventLoop,
        window: &winit::window::Window,
        _initial_title: String,
    ) -> Self {
        let (sender, actions) = mpsc::channel();
        struct Activation;
        impl accesskit::ActivationHandler for Activation {
            fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
                // The UI thread owns the tree and will publish it on the next frame.
                crate::wake();
                None
            }
        }
        struct NoopDeactivation;
        impl accesskit::DeactivationHandler for NoopDeactivation {
            fn deactivate_accessibility(&mut self) {}
        }
        let adapter = accesskit_winit::Adapter::with_direct_handlers(
            event_loop,
            window,
            Activation,
            ActionQueue(sender),
            NoopDeactivation,
        );
        Self {
            adapter,
            actions,
            scale: window.scale_factor(),
        }
    }

    /// Drain native requests on the window's UI thread before its next redraw.
    pub(crate) fn take_actions(&self) -> Vec<ActionRequest> {
        self.actions.try_iter().collect()
    }

    /// Forwards window events to AccessKit so OS focus and activation stay in sync.
    pub fn process_event(
        &mut self,
        window: &winit::window::Window,
        event: &winit::event::WindowEvent,
    ) {
        if let winit::event::WindowEvent::ScaleFactorChanged { scale_factor, .. } = event {
            self.scale = *scale_factor;
        }
        self.adapter.process_event(window, event);
    }

    /// Updates the native accessibility tree only if a screen reader is currently active.
    pub fn sync_if_active(
        &mut self,
        tree: &SemanticsTree,
        window_title: &str,
        focused_id: Option<u64>,
    ) {
        let scale = self.scale;
        self.adapter.update_if_active(|| {
            let mut update = build_tree_update(tree, window_title, focused_id);
            update.nodes[0]
                .1
                .set_transform(accesskit::Affine::scale(scale));
            update
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_platform::SemanticsState;

    #[test]
    fn static_text_is_exposed_as_the_accesskit_label_value() {
        use astra::prelude::*;
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        app.mount_and_render(
            text("Count: 1"),
            Constraints {
                max_width: 200.,
                max_height: 100.,
            },
        );
        let update = build_tree_update(&app.semantics, "Test", None);
        let label = &update.nodes[1].1;
        assert_eq!(label.role(), Role::Label);
        assert_eq!(label.value(), Some("Count: 1"));
    }

    #[test]
    fn native_value_request_adjusts_a_bound_slider() {
        use accesskit::ActionHandler;
        use astra::prelude::*;
        let level = signal(0.);
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        app.mount_and_render(
            slider_bind(level, 0., 100.).a11y_label("Volume"),
            Constraints {
                max_width: 300.,
                max_height: 50.,
            },
        );
        let tree = build_tree_update(&app.semantics, "Test", None);
        let (id, slider) = &tree.nodes[1];
        assert_eq!(slider.label(), Some("Volume"));
        assert_eq!(slider.numeric_value(), Some(0.));
        assert!(slider.supports_action(Action::SetValue));
        let (tx, rx) = mpsc::channel();
        ActionQueue(tx).do_action(accesskit::ActionRequest {
            target_tree: TreeId::ROOT,
            target_node: *id,
            action: Action::SetValue,
            data: Some(accesskit::ActionData::NumericValue(0.75)),
        });
        assert!(dispatch_request(&mut app, rx.try_recv().unwrap()).handled);
        assert_eq!(level.get(), 75.);
    }

    #[test]
    fn native_click_routes_to_the_same_enabled_button_as_keyboard() {
        use accesskit::ActionHandler;
        use astra::prelude::*;
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let activated = signal(false);
        app.mount_and_render(
            button("Save").on_click(move || activated.set(true)),
            Constraints {
                max_width: 200.,
                max_height: 100.,
            },
        );
        let tree = build_tree_update(&app.semantics, "Test", None);
        assert!(tree.nodes[1].1.supports_action(Action::Click));
        let (tx, rx) = mpsc::channel();
        ActionQueue(tx).do_action(accesskit::ActionRequest {
            target_tree: TreeId::ROOT,
            target_node: tree.nodes[1].0,
            action: Action::Click,
            data: None,
        });
        let request = rx.try_recv().unwrap();
        let id = request.target_node.0;
        let out = dispatch_request(&mut app, request);
        assert!(invoke_click_handler(&out.action.unwrap()));
        assert!(activated.get());
        let mut disabled = app.semantics.get(id).unwrap().clone();
        disabled.state.disabled = true;
        assert!(!convert_node(&disabled, &HashSet::new()).supports_action(Action::Click));
    }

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
