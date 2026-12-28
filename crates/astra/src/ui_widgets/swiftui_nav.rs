#![forbid(unsafe_code)]

//! Opt-in SwiftUI-inspired declarative navigation (`TypedNavigationPath` +
//! `navigation_destination`), searchable bar (`SearchableState` + `searchable_bar`),
//! and typed drag-and-drop (`DragPayload`, `DragDropSession`, `draggable_view`,
//! `drop_destination_view`).
//!
//! All APIs are pure, zero-unsafe, and strictly opt-in with zero breaking changes.

use crate::prelude::*;
use astra_widgets::ViewNode;

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a.clamp(0.0, 1.0))
}

// ---------------------------------------------------------------------------
// 1. Typed Declarative Navigation (SwiftUI NavigationStack / NavigationPath)
// ---------------------------------------------------------------------------

/// Compiler-checked, strongly typed navigation stack storing routes of type `R`.
///
/// Mirrors SwiftUI's `NavigationPath` with static type safety: an empty path represents
/// the root destination, and each [`push`](Self::push) adds a typed destination on top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedNavigationPath<R: Clone + PartialEq + 'static> {
    stack: Vec<R>,
}

impl<R: Clone + PartialEq + 'static> Default for TypedNavigationPath<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Clone + PartialEq + 'static> TypedNavigationPath<R> {
    /// Creates an empty navigation path positioned at the root view.
    #[must_use]
    pub fn new() -> Self {
        Self { stack: Vec::new() }
    }

    /// Pushes a typed route onto the navigation stack.
    pub fn push(&mut self, route: R) {
        self.stack.push(route);
    }

    /// Pops and returns the top route, or `None` if already at root.
    pub fn pop(&mut self) -> Option<R> {
        self.stack.pop()
    }

    /// Clears all pushed routes, returning immediately to the root view.
    pub fn pop_to_root(&mut self) {
        self.stack.clear();
    }

    /// Number of pushed routes above root (`0` when at root).
    #[must_use]
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    /// Returns `true` when positioned at root with no pushed routes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    /// Returns the currently active top route, or `None` when at root.
    #[must_use]
    pub fn current(&self) -> Option<&R> {
        self.stack.last()
    }

    /// Returns the full slice of pushed routes from bottom to top.
    #[must_use]
    pub fn routes(&self) -> &[R] {
        &self.stack
    }
}

/// Resolves the active destination for `path` into a concrete [`ViewNode`].
///
/// When `path` is empty, calls `root()`. Otherwise invokes `resolve(route)` on the top
/// route and converts the resulting view into a [`ViewNode`] so callers can compose
/// heterogeneous destination views inside a single parent without dynamic trait objects.
#[must_use]
pub fn navigation_destination<R, V>(
    path: &TypedNavigationPath<R>,
    root: impl FnOnce() -> ViewNode,
    resolve: impl FnOnce(&R) -> V,
) -> ViewNode
where
    R: Clone + PartialEq + 'static,
    V: View,
{
    match path.current() {
        Some(route) => {
            let mut next_id = 1;
            resolve(route).into_node(&mut next_id)
        }
        None => root(),
    }
}

// ---------------------------------------------------------------------------
// 2. Searchable Bar (SwiftUI .searchable + .searchSuggestions)
// ---------------------------------------------------------------------------

/// Pure state model backing a searchable bar and its filtered autocomplete suggestions.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchableState {
    /// Current search query string.
    pub query: String,
    /// Candidate suggestions to filter against [`query`](Self::query).
    pub suggestions: Vec<String>,
}

impl SearchableState {
    /// Creates a new [`SearchableState`] with an empty query and the given suggestions.
    #[must_use]
    pub fn new(suggestions: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            query: String::new(),
            suggestions: suggestions.into_iter().map(Into::into).collect(),
        }
    }

    /// Returns suggestions matching `query` (case-insensitive substring match).
    ///
    /// When `query.trim()` is empty, all configured suggestions are returned in order.
    #[must_use]
    pub fn filtered_suggestions(&self) -> Vec<&str> {
        let needle = self.query.trim().to_lowercase();
        if needle.is_empty() {
            return self.suggestions.iter().map(String::as_str).collect();
        }
        self.suggestions
            .iter()
            .filter(|item| item.to_lowercase().contains(&needle))
            .map(String::as_str)
            .collect()
    }

    /// Clears the current search query.
    pub fn clear(&mut self) {
        self.query.clear();
    }
}

/// SwiftUI-inspired `.searchable` wrapper pairing a reactive search input, live-filtered
/// suggestion chips, and the searchable `content` view underneath.
#[must_use]
pub fn searchable_bar(
    theme: &ThemeTokens,
    query_signal: Signal<String>,
    placeholder: &str,
    suggestions: &[&str],
    on_pick: impl Fn(String) + Clone + 'static,
    content: impl View + 'static,
) -> impl View {
    let current_query = query_signal.get();
    let mut state = SearchableState::new(suggestions.iter().copied());
    state.query = current_query.clone();

    let submit_signal = query_signal.clone();
    let submit_pick = on_pick.clone();
    let input = text_field(placeholder)
        .flex_grow(1.0)
        .on_text_submit(move |submitted| {
            submit_signal.set(submitted.clone());
            submit_pick(submitted);
        });

    let mut bar_row = hstack(8.0)
        .push(icon("search", 14.0))
        .push(input);

    if !current_query.is_empty() {
        let clear_signal = query_signal.clone();
        bar_row = bar_row.push(
            button("Clear")
                .style(ButtonStyle::Ghost)
                .on_click(move || clear_signal.set(String::new())),
        );
    }

    let search_header = container(bar_row.align_items(CrossAlign::Center).fill_width())
        .pad_xy(12.0, 8.0)
        .rounded(theme.radius_md())
        .background(theme.surface)
        .border(1.0, theme.border())
        .fill_width();

    let filtered = state.filtered_suggestions();
    let mut root = vstack(10.0).push(search_header);

    if !filtered.is_empty() {
        let mut chip_row = hstack(6.0);
        for item in filtered {
            let sig = query_signal.clone();
            let pick = on_pick.clone();
            let chosen = item.to_owned();
            chip_row = chip_row.push(
                button(item)
                    .style(ButtonStyle::Ghost)
                    .on_click(move || {
                        sig.set(chosen.clone());
                        pick(chosen.clone());
                    }),
            );
        }
        let suggestion_bar = container(chip_row.align_items(CrossAlign::Center).fill_width())
            .pad_xy(10.0, 6.0)
            .rounded(theme.radius_sm())
            .background(with_alpha(theme.surface, 0.72))
            .border(1.0, theme.border())
            .fill_width();
        root = root.push(suggestion_bar);
    }

    root.push(content).fill_width()
}

// ---------------------------------------------------------------------------
// 3. Typed Drag & Drop (SwiftUI .draggable / .dropDestination)
// ---------------------------------------------------------------------------

/// Typed payload carried during an in-flight drag-and-drop operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragPayload {
    /// Semantic MIME-like or domain kind tag (e.g. `"text/plain"`, `"task-card"`).
    pub kind: String,
    /// Serialized payload body.
    pub data: String,
}

impl DragPayload {
    /// Constructs a new [`DragPayload`] with the given `kind` and `data`.
    #[must_use]
    pub fn new(kind: impl Into<String>, data: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            data: data.into(),
        }
    }
}

/// Pure state machine coordinating active drag payloads, hover targets, and type-filtered drops.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DragDropSession {
    /// Currently dragged payload, or `None` when idle.
    pub active_payload: Option<DragPayload>,
    /// Identifier of the drop zone currently hovered by the pointer, if any.
    pub hover_target: Option<String>,
}

impl DragDropSession {
    /// Creates an idle [`DragDropSession`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a drag session with `payload`, clearing any stale hover target.
    pub fn begin_drag(&mut self, payload: DragPayload) {
        self.active_payload = Some(payload);
        self.hover_target = None;
    }

    /// Marks `target_id` as the currently hovered drop destination while a drag is active.
    pub fn hover(&mut self, target_id: impl Into<String>) {
        if self.active_payload.is_some() {
            self.hover_target = Some(target_id.into());
        }
    }

    /// Attempts to complete the drag onto `target_id` if the active payload's `kind` matches
    /// one of `accepted_kinds`.
    ///
    /// On a match, consumes and returns the payload and clears `hover_target`.
    /// On a mismatch (or when idle), returns `None` and leaves any active drag intact so the
    /// user can continue dragging to a compatible target or [`cancel`](Self::cancel).
    pub fn drop_on(&mut self, target_id: &str, accepted_kinds: &[&str]) -> Option<DragPayload> {
        let accepted = self
            .active_payload
            .as_ref()
            .is_some_and(|payload| accepted_kinds.iter().any(|kind| *kind == payload.kind));

        if !accepted {
            if self.hover_target.as_deref() == Some(target_id) {
                self.hover_target = None;
            }
            return None;
        }

        self.hover_target = None;
        self.active_payload.take()
    }

    /// Cancels any active drag and clears the hover target.
    pub fn cancel(&mut self) {
        self.active_payload = None;
        self.hover_target = None;
    }

    /// Returns `true` if a payload is currently being dragged.
    #[must_use]
    pub fn is_dragging(&self) -> bool {
        self.active_payload.is_some()
    }

    /// Returns `true` if a drag is active and currently hovering `target_id`.
    #[must_use]
    pub fn is_targeting(&self, target_id: &str) -> bool {
        self.active_payload.is_some() && self.hover_target.as_deref() == Some(target_id)
    }
}

/// SwiftUI-inspired `.draggable` view wrapper attaching a drag handle affordance and
/// accessible label to `child`.
#[must_use]
pub fn draggable_view(label: &str, child: impl View + 'static) -> impl View {
    let mut header = hstack(6.0).push(icon("grip-vertical", 12.0));
    if !label.is_empty() {
        header = header.push(txt!("{}", label).font_size(11.0).muted());
    }

    container(
        col![6.0;
            header.align_items(CrossAlign::Center),
            child,
        ]
        .fill_width(),
    )
    .a11y_label(label)
    .fill_width()
}

/// SwiftUI-inspired `.dropDestination` view wrapper highlighting its border and surface
/// fill when `is_targeted` is `true`.
#[must_use]
pub fn drop_destination_view(
    theme: &ThemeTokens,
    is_targeted: bool,
    child: impl View + 'static,
) -> impl View {
    let bg = if is_targeted {
        with_alpha(theme.accent, 0.14)
    } else {
        with_alpha(theme.surface, 0.55)
    };
    let (border_width, border_color) = if is_targeted {
        (2.0, theme.accent)
    } else {
        (1.0, theme.border())
    };
    let shadow_blur = if is_targeted { 14.0 } else { 0.0 };

    container(child)
        .pad(12.0)
        .rounded(theme.radius_md())
        .background(bg)
        .border(border_width, border_color)
        .shadow(shadow_blur, with_alpha(theme.accent, 0.28))
        .fill_width()
}

#[cfg(test)]
mod tests {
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
}
