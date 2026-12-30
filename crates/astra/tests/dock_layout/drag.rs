use super::*;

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
