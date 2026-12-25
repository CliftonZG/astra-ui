//! Headless dock-layout tests (P5): static render, tab activate/close via the unified command
//! path, divider resize reusing the P0 split machinery, nested docks with independent dividers,
//! and the zero-work repeat-frame invariant.
//!
//! Tests use only public APIs: the semantics tree and hit-target list from [`TestScene`], plus the
//! model itself. The dock reports caller actions (`dock:activate/close/resize:..`); the harness
//! applies the model mutation, exactly as a real app would.

use astra::events::KeyMods;
use astra::prelude::*;
use astra::testing::{PreviewEnv, PreviewMatrix, TestScene};
use astra_platform::{AccessibilityAction, SemanticsRole};
use astra_widgets::{PaneId, SplitAxis};

const W: f32 = 400.0;
const H: f32 = 240.0;

fn bounds() -> Constraints {
    Constraints {
        max_width: W,
        max_height: H,
    }
}

/// Two side-by-side panes: pane 1 holds "a.rs"; pane 2 holds "b.rs".
fn two_pane() -> DockLayout<String> {
    let (mut dock, _p1) = DockLayout::new(vec!["a.rs".to_string(), "b.rs".to_string()]);
    dock.split_with_tab(&"b.rs".to_string(), SplitAxis::Horizontal);
    dock
}

fn view(model: &DockLayout<String>) -> DockView<'_, String, impl Fn(&String) -> Text> {
    dock(model, |t: &String| text(t.clone()))
        .titles(|t| t.clone())
        .size(W, H)
}

/// All `on_click` actions currently present on hit targets.
fn actions(scene: &TestScene) -> Vec<String> {
    scene
        .host
        .hit_targets
        .targets()
        .iter()
        .filter_map(|t| t.action.clone())
        .collect()
}

#[test]
fn dock_renders_pane_per_leaf_with_tabbar() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    let snap = scene.render(view(&model));

    assert_eq!(
        snap.get_all_by_role(SemanticsRole::TabList).len(),
        2,
        "one tab bar per pane"
    );
    let tabs = snap.get_all_by_role(SemanticsRole::Tab);
    assert_eq!(tabs.len(), 2, "one tab per leaf pane");
    for tab in &tabs {
        assert_eq!(
            tab.state.selected,
            Some(true),
            "active tab reports aria-selected"
        );
    }
    assert_eq!(snap.get_all_by_role(SemanticsRole::Splitter).len(), 1);

    // A close affordance per tab.
    let closes = actions(&scene)
        .into_iter()
        .filter(|a| a.starts_with("dock:close:"))
        .count();
    assert_eq!(closes, 2);
}

#[test]
fn tab_click_activates_via_command_path() {
    let mut model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));

    let outcome = scene
        .click_label("b.rs")
        .expect("b.rs tab has a hit target");
    let action = outcome.action.expect("activate action");
    assert!(action.starts_with("dock:activate:"), "got {action}");

    model.activate(&"b.rs".to_string());
    let snap = scene.render(view(&model));
    let b = snap
        .get_by_role_and_label(SemanticsRole::Tab, "b.rs")
        .expect("b.rs tab");
    assert_eq!(b.state.selected, Some(true));
}

#[test]
fn tab_activation_resolves_on_keyboard_and_accessibility() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));

    // Focus the "b.rs" tab and activate via Enter; same action as a pointer press.
    let b_id = scene
        .host
        .semantics
        .iter()
        .find(|(_, n)| n.label == "b.rs")
        .map(|(id, _)| *id)
        .expect("b.rs semantics");
    scene.host.hit_targets.set_focus(Some(b_id));
    let keyed = scene.dispatch(UiEvent::KeyDown {
        key: "Enter".to_string(),
        mods: Default::default(),
    });
    assert!(keyed
        .action
        .as_deref()
        .unwrap()
        .starts_with("dock:activate:"));

    let acc = scene
        .host
        .dispatch_accessibility_action(b_id, AccessibilityAction::Press);
    assert!(acc.action.as_deref().unwrap().starts_with("dock:activate:"));
}

#[test]
fn disabled_is_not_a_concern_but_close_targets_the_right_tab() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let close_b = actions(&scene)
        .into_iter()
        .find(|a| a.starts_with("dock:close:") && a.ends_with("b.rs"))
        .expect("close b.rs action");
    assert!(
        close_b.contains(":2:"),
        "close action carries pane id: {close_b}"
    );
}

#[test]
fn tab_close_removes_and_closes_emptied_pane() {
    let mut model = two_pane();
    assert_eq!(model.panel_count(), 2);
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));

    let close_b = actions(&scene)
        .into_iter()
        .find(|a| a.starts_with("dock:close:") && a.ends_with("b.rs"))
        .expect("close b.rs");
    let outcome = scene
        .click_action(&close_b)
        .expect("close affordance hit target");
    assert_eq!(outcome.action.as_deref(), Some(close_b.as_str()));

    model.close_tab(&"b.rs".to_string());
    assert_eq!(model.panel_count(), 1, "emptied non-last pane closed");
    let snap = scene.render(view(&model));
    assert!(snap.get_by_label("b.rs").is_none(), "closed tab is gone");
}

/// The vertical divider handle is tall and thin; the horizontal one is wide and short.
fn vertical_divider(scene: &TestScene) -> astra::hit_test::HitTarget {
    scene
        .host
        .hit_targets
        .targets()
        .iter()
        .find(|t| {
            t.action
                .as_deref()
                .is_some_and(|a| a.starts_with("dock:resize:"))
                && t.rect.height > t.rect.width
        })
        .cloned()
        .expect("vertical divider handle")
}

#[test]
fn divider_drag_changes_ratio_and_relayouts() {
    let mut model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));

    let divider = vertical_divider(&scene);
    let cx = divider.rect.x + divider.rect.width / 2.0;
    let cy = divider.rect.y + divider.rect.height / 2.0;
    scene.dispatch(UiEvent::PointerDown { x: cx, y: cy });
    let moved = scene.dispatch(UiEvent::PointerMove {
        x: cx + 60.0,
        y: cy,
    });
    scene.dispatch(UiEvent::PointerUp);
    let action = moved.action.expect("resize action emitted on change");
    assert!(action.starts_with("dock:resize:"), "got {action}");

    // Caller maps the boundary key to a model resize; re-render reflects the wider left pane.
    let before = model.layout(PaneRect {
        x: 0.0,
        y: 0.0,
        width: W,
        height: H,
    })[0]
        .1
        .width;
    model.resize(PaneId(1), 0.65);
    let after = model.layout(PaneRect {
        x: 0.0,
        y: 0.0,
        width: W,
        height: H,
    })[0]
        .1
        .width;
    assert!(after > before, "left pane grew after resize");
    scene.render(view(&model));
}

#[test]
fn divider_drag_zero_work_without_movement() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let divider = vertical_divider(&scene);
    let cx = divider.rect.x + divider.rect.width / 2.0;
    let cy = divider.rect.y + divider.rect.height / 2.0;
    scene.dispatch(UiEvent::PointerDown { x: cx, y: cy });
    // A move that does not change the clamped ratio emits no action.
    let same = scene.dispatch(UiEvent::PointerMove { x: cx, y: cy });
    scene.dispatch(UiEvent::PointerUp);
    assert_eq!(same.action, None, "no resize action without a ratio change");
}

#[test]
fn escape_cancels_divider_drag() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let divider = vertical_divider(&scene);
    let cx = divider.rect.x + divider.rect.width / 2.0;
    let cy = divider.rect.y + divider.rect.height / 2.0;
    scene.dispatch(UiEvent::PointerDown { x: cx, y: cy });
    scene.dispatch(UiEvent::PointerMove {
        x: cx + 40.0,
        y: cy,
    });
    assert!(scene.host.is_dragging_split());
    scene.dispatch(UiEvent::KeyDown {
        key: "Escape".to_string(),
        mods: Default::default(),
    });
    assert!(
        !scene.host.is_dragging_split(),
        "escape clears drag capture"
    );
}

#[test]
fn keyboard_resize_steps_divider() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let divider_id = vertical_divider(&scene).id;
    scene.host.hit_targets.set_focus(Some(divider_id));
    let outcome = scene.dispatch(UiEvent::KeyDown {
        key: "ArrowRight".to_string(),
        mods: Default::default(),
    });
    assert!(outcome
        .action
        .as_deref()
        .unwrap()
        .starts_with("dock:resize:"));
}

#[test]
fn divider_accessibility_increment_decrement() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let divider_id = vertical_divider(&scene).id;
    let outcome = scene
        .host
        .dispatch_accessibility_action(divider_id, AccessibilityAction::Increment);
    assert!(outcome
        .action
        .as_deref()
        .unwrap()
        .starts_with("dock:resize:"));
}

/// Nested dock: pane 1 (left) | right subtree split vertically into pane 2 / pane 3.
fn nested() -> DockLayout<String> {
    let (mut dock, _p1) = DockLayout::new(vec!["a".to_string(), "b".to_string()]);
    let p2 = dock
        .split_with_tab(&"b".to_string(), SplitAxis::Horizontal)
        .unwrap();
    dock.add_tab(p2, "c".to_string());
    dock.split_with_tab(&"c".to_string(), SplitAxis::Vertical);
    dock
}

#[test]
fn nested_dock_isolated() {
    let model = nested();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));

    // Two internal boundaries -> two dividers with distinct resize-action keys.
    let resize_keys: Vec<String> = actions(&scene)
        .into_iter()
        .filter(|a| a.starts_with("dock:resize:"))
        .collect();
    assert_eq!(resize_keys.len(), 2, "one divider per internal boundary");
    assert_ne!(resize_keys[0], resize_keys[1], "distinct boundary keys");

    // Drag the inner (horizontal line) divider: emits a resize for the 2|3 boundary only.
    let inner = scene
        .host
        .hit_targets
        .targets()
        .iter()
        .find(|t| {
            t.action
                .as_deref()
                .is_some_and(|a| a.starts_with("dock:resize:"))
                && t.rect.width > t.rect.height
        })
        .cloned()
        .expect("inner horizontal divider");
    let cx = inner.rect.x + inner.rect.width / 2.0;
    let cy = inner.rect.y + inner.rect.height / 2.0;
    scene.dispatch(UiEvent::PointerDown { x: cx, y: cy });
    let moved = scene.dispatch(UiEvent::PointerMove {
        x: cx,
        y: cy + 30.0,
    });
    scene.dispatch(UiEvent::PointerUp);
    let action = moved.action.expect("inner divider resize");
    assert_eq!(
        action,
        inner.action.unwrap(),
        "only the dragged boundary resizes"
    );
}

#[test]
fn repeat_frame_zero_work() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let second = scene.render(view(&model));
    assert_eq!(second.profile.layouts_recomputed, 0, "no layout recompute");
    assert_eq!(second.profile.nodes_repainted, 0, "no repaint");
}

// ---------------------------------------------------------------------------------------------
// FEAT-E: draggable tabs (reorder / move across panes / edge-split out).
// ---------------------------------------------------------------------------------------------

/// The hit target for a tab by its title.
fn tab_target(scene: &TestScene, title: &str) -> astra::hit_test::HitTarget {
    let id = scene
        .host
        .semantics
        .iter()
        .find(|(_, n)| n.label == title)
        .map(|(id, _)| *id)
        .expect("tab semantics");
    scene
        .host
        .hit_targets
        .targets()
        .iter()
        .find(|t| t.id == id)
        .cloned()
        .expect("tab hit target")
}

fn center(t: &astra::hit_test::HitTarget) -> (f32, f32) {
    (
        t.rect.x + t.rect.width / 2.0,
        t.rect.y + t.rect.height / 2.0,
    )
}

#[test]
fn subthreshold_press_is_activate_not_drag() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let b = tab_target(&scene, "b.rs");
    let (cx, cy) = center(&b);
    let down = scene.dispatch(UiEvent::PointerDown { x: cx, y: cy });
    // A tiny move under the threshold stays a click.
    scene.dispatch(UiEvent::PointerMove { x: cx + 1.0, y: cy });
    let up = scene.dispatch(UiEvent::PointerUp);
    assert!(down
        .action
        .as_deref()
        .unwrap()
        .starts_with("dock:activate:"));
    assert_eq!(up.action, None, "sub-threshold release is not a move");
    assert!(!scene.host.is_dragging_tab());
}

#[test]
fn tab_drag_moves_across_panes() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let a = tab_target(&scene, "a.rs"); // pane 1
    let (ax, ay) = center(&a);
    // Drag "a.rs" into pane 2's center (right half).
    scene.dispatch(UiEvent::PointerDown { x: ax, y: ay });
    scene.dispatch(UiEvent::PointerMove {
        x: ax + 20.0,
        y: ay + 20.0,
    });
    assert!(
        scene.host.is_dragging_tab(),
        "drag captured after threshold"
    );
    scene.dispatch(UiEvent::PointerMove { x: 300.0, y: 120.0 });
    let up = scene.dispatch(UiEvent::PointerUp);
    let action = up.action.expect("movetab action on drop");
    assert!(action.starts_with("dock:movetab:"), "got {action}");
    assert!(action.contains("->2"), "moved into pane 2: {action}");
    assert!(!scene.host.is_dragging_tab(), "capture cleared on drop");
}

#[test]
fn tab_drag_edge_splits_out() {
    let (mut model, p1) = DockLayout::new(vec!["a.rs".to_string(), "b.rs".to_string()]);
    let _ = p1;
    model.split_with_tab(&"b.rs".to_string(), SplitAxis::Horizontal);
    // Add a 2nd tab to pane 1 so it could split.
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let a = tab_target(&scene, "a.rs");
    let (ax, ay) = center(&a);
    scene.dispatch(UiEvent::PointerDown { x: ax, y: ay });
    scene.dispatch(UiEvent::PointerMove {
        x: ax + 20.0,
        y: ay + 20.0,
    });
    // Drop on pane 2's far-right edge -> splittab with a horizontal axis.
    scene.dispatch(UiEvent::PointerMove { x: 395.0, y: 120.0 });
    let up = scene.dispatch(UiEvent::PointerUp);
    let action = up.action.expect("splittab action");
    assert!(action.starts_with("dock:splittab:"), "got {action}");
    assert!(action.ends_with(":h"), "horizontal edge split: {action}");
}

#[test]
fn escape_cancels_tab_drag() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let a = tab_target(&scene, "a.rs");
    let (ax, ay) = center(&a);
    scene.dispatch(UiEvent::PointerDown { x: ax, y: ay });
    scene.dispatch(UiEvent::PointerMove {
        x: ax + 30.0,
        y: ay,
    });
    assert!(scene.host.is_dragging_tab());
    scene.dispatch(UiEvent::KeyDown {
        key: "Escape".to_string(),
        mods: Default::default(),
    });
    assert!(!scene.host.is_dragging_tab(), "escape clears the tab drag");
}

#[test]
fn keyboard_moves_tab_within_and_across_panes() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let a = tab_target(&scene, "a.rs");
    scene.host.hit_targets.set_focus(Some(a.id));
    // Ctrl+ArrowRight reorders within the pane.
    let reorder = scene.dispatch(UiEvent::KeyDown {
        key: "ArrowRight".to_string(),
        mods: KeyMods {
            primary: true,
            ..Default::default()
        },
    });
    assert!(reorder
        .action
        .as_deref()
        .unwrap()
        .starts_with("dock:movetab:"));
    // Ctrl+Shift+ArrowRight moves to the adjacent pane.
    let moved = scene.dispatch(UiEvent::KeyDown {
        key: "ArrowRight".to_string(),
        mods: KeyMods {
            primary: true,
            shift: true,
            ..Default::default()
        },
    });
    assert!(moved.action.as_deref().unwrap().contains("->next"));
}

#[test]
fn unmount_clears_dragging_tab() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let a = tab_target(&scene, "a.rs");
    let (ax, ay) = center(&a);
    scene.dispatch(UiEvent::PointerDown { x: ax, y: ay });
    scene.dispatch(UiEvent::PointerMove {
        x: ax + 30.0,
        y: ay,
    });
    assert!(scene.host.is_dragging_tab());
    scene.render(text("no dock here"));
    assert!(!scene.host.is_dragging_tab(), "capture cleared on unmount");
}

#[test]
fn preview_matrix_renders_dock_in_every_cell() {
    // Dark/light x LTR/RTL x two sizes: every cell renders a two-pane dock with the active tab
    // selected and no panics (structural, deterministic).
    let build = || {
        let model = two_pane();
        // Own the model inside the cell so the borrow lives for the render.
        move_into_dock(model)
    };
    let cells = PreviewMatrix::new([
        PreviewEnv::dark().size(W, H),
        PreviewEnv::light().size(W, H),
        PreviewEnv::dark()
            .with_locale(astra_platform::Locale::parse("ar-SA").unwrap())
            .size(W, H),
        PreviewEnv::light().size(600.0, 360.0),
    ])
    .render(build);
    assert_eq!(cells.len(), 4);
    for cell in &cells {
        let tabs: Vec<_> = cell
            .snapshot
            .semantics
            .iter()
            .filter(|n| n.role == SemanticsRole::Tab)
            .collect();
        assert_eq!(
            tabs.len(),
            2,
            "two tabs rendered in cell {}",
            cell.env.label()
        );
        assert!(
            tabs.iter().all(|t| t.state.selected == Some(true)),
            "the only tab per pane is active in {}",
            cell.env.label()
        );
    }
}

/// Builds an owning dock view over `model` so it can be returned from a preview closure.
fn move_into_dock(model: DockLayout<String>) -> impl View {
    OwnedDock { model }
}

struct OwnedDock {
    model: DockLayout<String>,
}

impl View for OwnedDock {
    fn into_node(self, next_id: &mut u64) -> astra_widgets::ViewNode {
        dock(&self.model, |t: &String| text(t.clone()))
            .titles(|t| t.clone())
            .size(W, H)
            .into_node(next_id)
    }
}

// ---------------------------------------------------------------------------------------------
// P5.1: `Tab`/`TabList` roles + keyboard edge-dock.
// ---------------------------------------------------------------------------------------------

#[test]
fn dock_tab_reports_tab_role() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    let snap = scene.render(view(&model));

    // The tab bars are `TabList` and the tabs are `Tab`; the active tab stays selected.
    assert_eq!(snap.get_all_by_role(SemanticsRole::TabList).len(), 2);
    let tabs = snap.get_all_by_role(SemanticsRole::Tab);
    assert_eq!(tabs.len(), 2);
    for tab in &tabs {
        assert_eq!(tab.state.selected, Some(true), "active tab is selected");
    }
}

#[test]
fn dock_tab_role_unchanged_interaction() {
    // Role swap is announcement-only: click-activate and close must still work (Decision A1).
    let mut model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));

    let activate = scene.click_label("b.rs").expect("b.rs tab hit target");
    assert!(activate
        .action
        .as_deref()
        .unwrap()
        .starts_with("dock:activate:"));

    let close_b = actions(&scene)
        .into_iter()
        .find(|a| a.starts_with("dock:close:") && a.ends_with("b.rs"))
        .expect("close b.rs action");
    let closed = scene.click_action(&close_b).expect("close hit target");
    assert_eq!(closed.action.as_deref(), Some(close_b.as_str()));

    model.close_tab(&"b.rs".to_string());
    let snap = scene.render(view(&model));
    assert!(snap.get_by_label("b.rs").is_none(), "closed tab is gone");
}

/// A dock whose first pane keeps two tabs (so it can split out via the keyboard): pane 1 holds
/// "a.rs" + "a2.rs"; "b.rs" is split off into its own pane.
fn two_tab_first_pane() -> DockLayout<String> {
    let (mut dock, _p1) = DockLayout::new(vec![
        "a.rs".to_string(),
        "a2.rs".to_string(),
        "b.rs".to_string(),
    ]);
    dock.split_with_tab(&"b.rs".to_string(), SplitAxis::Horizontal);
    dock
}

#[test]
fn keyboard_edge_dock_splits_tab() {
    let model = two_tab_first_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let a = tab_target(&scene, "a.rs");
    scene.host.hit_targets.set_focus(Some(a.id));

    // Ctrl+Alt+Right -> horizontal split-out of the focused tab's own pane.
    let right = scene.dispatch(UiEvent::KeyDown {
        key: "ArrowRight".to_string(),
        mods: KeyMods {
            primary: true,
            alt: true,
            ..Default::default()
        },
    });
    let action = right.action.expect("splittab action");
    assert!(action.starts_with("dock:splittab:"), "got {action}");
    assert!(action.ends_with(":h"), "horizontal axis: {action}");
    // Source pane is both source and split target: `splittab:{pane}:{key}@{pane}:h`.
    assert!(action.contains("@"), "encodes the split target: {action}");

    // Ctrl+Alt+Down -> vertical split-out.
    let down = scene.dispatch(UiEvent::KeyDown {
        key: "ArrowDown".to_string(),
        mods: KeyMods {
            primary: true,
            alt: true,
            ..Default::default()
        },
    });
    assert!(down.action.as_deref().unwrap().ends_with(":v"), "vertical");
}

#[test]
fn keyboard_edge_dock_noop_on_lone_tab() {
    // "b.rs" is the only tab in pane 2: a keyboard split-out is unhandled (Decision B1).
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let b = tab_target(&scene, "b.rs");
    scene.host.hit_targets.set_focus(Some(b.id));

    let outcome = scene.dispatch(UiEvent::KeyDown {
        key: "ArrowRight".to_string(),
        mods: KeyMods {
            primary: true,
            alt: true,
            ..Default::default()
        },
    });
    assert_eq!(outcome.action, None, "lone-tab pane does not split out");
}

#[test]
fn keyboard_edge_dock_alt_beats_shift() {
    // When both alt and shift are held, alt (split-out) wins over shift (move) (Decision B2).
    let model = two_tab_first_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let a = tab_target(&scene, "a.rs");
    scene.host.hit_targets.set_focus(Some(a.id));

    let outcome = scene.dispatch(UiEvent::KeyDown {
        key: "ArrowRight".to_string(),
        mods: KeyMods {
            primary: true,
            shift: true,
            alt: true,
        },
    });
    let action = outcome.action.expect("action emitted");
    assert!(
        action.starts_with("dock:splittab:"),
        "split-out wins: {action}"
    );
}

#[test]
fn dock_roles_zero_work_repeat() {
    // Role is a static per-node attribute: rendering an unchanged dock twice stays zero-work.
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let second = scene.render(view(&model));
    assert_eq!(second.profile.layouts_recomputed, 0, "no layout recompute");
    assert_eq!(second.profile.nodes_repainted, 0, "no repaint");
}

#[test]
fn unmount_clears_dragging_split_id_for_dock() {
    let model = two_pane();
    let mut scene = TestScene::new(bounds());
    scene.render(view(&model));
    let divider = vertical_divider(&scene);
    let cx = divider.rect.x + divider.rect.width / 2.0;
    let cy = divider.rect.y + divider.rect.height / 2.0;
    scene.dispatch(UiEvent::PointerDown { x: cx, y: cy });
    scene.dispatch(UiEvent::PointerMove {
        x: cx + 20.0,
        y: cy,
    });
    assert!(scene.host.is_dragging_split());
    scene.render(text("no dock here"));
    assert!(
        !scene.host.is_dragging_split(),
        "capture cleared on unmount"
    );
}
