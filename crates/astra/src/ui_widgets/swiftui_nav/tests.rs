use super::*;
use astra_reactive::ReactiveRuntime;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq, Eq)]
enum AppRoute {
    Detail(u32),
    Settings,
}

fn viewport() -> Constraints {
    Constraints {
        max_width: 960.0,
        max_height: 640.0,
    }
}

fn find_label(node: &ViewNode, needle: &str) -> bool {
    if node.label.as_deref() == Some(needle) {
        return true;
    }
    node.children.iter().any(|child| find_label(child, needle))
}

fn find_click_action_for_label(node: &ViewNode, needle: &str) -> Option<String> {
    if node.label.as_deref() == Some(needle) {
        if let Some(action) = node.modifiers.on_click.clone() {
            return Some(action);
        }
    }
    node.children
        .iter()
        .find_map(|child| find_click_action_for_label(child, needle))
}

#[test]
fn typed_navigation_path_push_pop_and_pop_to_root() {
    let mut path = TypedNavigationPath::<AppRoute>::new();
    assert!(path.is_empty());
    assert_eq!(path.depth(), 0);
    assert_eq!(path.current(), None);
    assert!(path.routes().is_empty());

    path.push(AppRoute::Detail(42));
    path.push(AppRoute::Settings);
    assert_eq!(path.depth(), 2);
    assert_eq!(path.current(), Some(&AppRoute::Settings));
    assert_eq!(path.routes(), &[AppRoute::Detail(42), AppRoute::Settings]);

    assert_eq!(path.pop(), Some(AppRoute::Settings));
    assert_eq!(path.current(), Some(&AppRoute::Detail(42)));
    assert_eq!(path.depth(), 1);

    path.push(AppRoute::Settings);
    path.pop_to_root();
    assert!(path.is_empty());
    assert_eq!(path.pop(), None);
}

#[test]
fn navigation_destination_resolves_root_and_typed_routes() {
    let mut path = TypedNavigationPath::<AppRoute>::new();
    let root_node = navigation_destination(
        &path,
        || {
            let mut id = 1;
            text("Home Root").into_node(&mut id)
        },
        |route| txt!("Route: {route:?}"),
    );
    assert!(find_label(&root_node, "Home Root"));

    path.push(AppRoute::Detail(7));
    let detail_node = navigation_destination(
        &path,
        || {
            let mut id = 1;
            text("Home Root").into_node(&mut id)
        },
        |route| match route {
            AppRoute::Detail(id) => txt!("Item #{id}"),
            AppRoute::Settings => txt!("Settings"),
        },
    );
    assert!(find_label(&detail_node, "Item #7"));

    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    app.mount_and_render(detail_node, viewport());
    assert!(!app.display_list().commands.is_empty());
}

#[test]
fn searchable_state_filters_case_insensitively_and_clears() {
    let mut state = SearchableState::new(["Shaders", "Layout Engine", "Shadow Pass"]);
    assert_eq!(
        state.filtered_suggestions(),
        vec!["Shaders", "Layout Engine", "Shadow Pass"]
    );

    state.query = "  SHA  ".to_owned();
    assert_eq!(state.filtered_suggestions(), vec!["Shaders", "Shadow Pass"]);

    state.query = "nonexistent".to_owned();
    assert!(state.filtered_suggestions().is_empty());

    state.clear();
    assert!(state.query.is_empty());
    assert_eq!(state.filtered_suggestions().len(), 3);
}

#[test]
fn searchable_bar_mounts_filters_suggestions_and_invokes_pick() {
    clear_click_handlers();
    let rt = ReactiveRuntime::new();
    let query = Signal::new(&rt, "lay".to_owned());
    let picked: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let picked_cb = Rc::clone(&picked);
    let theme = ThemeTokens::dark();

    let view = searchable_bar(
        &theme,
        query.clone(),
        "Search modules...",
        &["Layout Engine", "Shaders", "Layer Tree"],
        move |val| {
            *picked_cb.borrow_mut() = Some(val);
        },
        text("Workspace Body"),
    );

    let mut id = 1;
    let node = view.into_node(&mut id);
    assert!(find_label(&node, "Layout Engine"));
    assert!(find_label(&node, "Layer Tree"));
    assert!(!find_label(&node, "Shaders"));
    assert!(find_label(&node, "Workspace Body"));

    let action_id = find_click_action_for_label(&node, "Layout Engine")
        .expect("suggestion button should have a click handler");
    assert!(invoke_click_handler(&action_id));
    assert_eq!(query.get(), "Layout Engine");
    assert_eq!(picked.borrow().as_deref(), Some("Layout Engine"));

    let mut app = AstraApp::new(theme, StyleSheet::default());
    app.mount_and_render(node, viewport());
    assert!(!app.display_list().commands.is_empty());
}

#[test]
fn drag_drop_session_type_filtered_drop_accepts_and_rejects() {
    let mut session = DragDropSession::new();
    assert!(!session.is_dragging());

    session.begin_drag(DragPayload::new("task-card", "ASTRA-101"));
    assert!(session.is_dragging());

    session.hover("bin-files");
    assert!(session.is_targeting("bin-files"));

    // Mismatched kind is rejected while keeping the active drag alive.
    assert_eq!(session.drop_on("bin-files", &["file-path"]), None);
    assert!(session.is_dragging());
    assert_eq!(session.hover_target, None);

    // Compatible target accepts and consumes the payload.
    session.hover("lane-done");
    assert!(session.is_targeting("lane-done"));
    let dropped = session.drop_on("lane-done", &["task-card", "epic-card"]);
    assert_eq!(dropped, Some(DragPayload::new("task-card", "ASTRA-101")));
    assert!(!session.is_dragging());
    assert_eq!(session.hover_target, None);
}

#[test]
fn drag_drop_session_cancel_clears_active_drag_and_hover() {
    let mut session = DragDropSession::new();
    session.begin_drag(DragPayload::new("text/plain", "hello"));
    session.hover("editor-pane");
    assert!(session.is_targeting("editor-pane"));

    session.cancel();
    assert_eq!(session.active_payload, None);
    assert_eq!(session.hover_target, None);
    assert_eq!(session.drop_on("editor-pane", &["text/plain"]), None);
}

#[test]
fn draggable_and_drop_destination_views_render_targeted_and_idle() {
    let theme = ThemeTokens::dark();
    let drag_view = draggable_view("Task Card", text("Implement SwiftUI nav"));
    let mut id = 1;
    let drag_node = drag_view.into_node(&mut id);
    assert_eq!(drag_node.modifiers.a11y_label.as_deref(), Some("Task Card"));
    assert!(find_label(&drag_node, "Implement SwiftUI nav"));

    let mut id_idle = 1;
    let idle_zone = drop_destination_view(&theme, false, text("Drop here")).into_node(&mut id_idle);
    let mut id_active = 1;
    let active_zone =
        drop_destination_view(&theme, true, text("Release to drop")).into_node(&mut id_active);

    assert_eq!(idle_zone.modifiers.border.map(|(w, _)| w), Some(1.0));
    assert_eq!(active_zone.modifiers.border.map(|(w, _)| w), Some(2.0));
    assert_ne!(idle_zone.modifiers.background, active_zone.modifiers.background);

    let mut app = AstraApp::new(theme, StyleSheet::default());
    app.mount_and_render(col![12.0; drag_node, idle_zone, active_zone], viewport());
    assert!(!app.display_list().commands.is_empty());
}
