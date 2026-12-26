//! Integration tests for `TabRow::strip` accessibility/roving focus, `DockView` `.tab_key`/dirty/icon,
//! and 2px keyboard focus rings on `Button`, `Tab`, and `DockTab`.

use astra::events::KeyMods;
use astra::prelude::*;
use astra::testing::TestScene;
use astra_platform::SemanticsRole;
use astra_render::DrawCommand;
use astra_widgets::{TabItem, TabRow};

fn key(k: &str) -> UiEvent {
    UiEvent::KeyDown {
        key: k.to_owned(),
        mods: KeyMods::default(),
    }
}

#[test]
fn tab_row_strip_emits_tablist_tab_roles_roving_arrows_and_focus_ring() {
    let tabs = TabRow::new(
        vec![
            TabItem::new("problems", "Problems"),
            TabItem::new("disabled", "Disabled").disabled(true),
            TabItem::new("terminal", "Terminal"),
            TabItem::new("logcat", "Logcat"),
        ],
        0,
    );
    let mut scene = TestScene::new(Constraints {
        max_width: 480.0,
        max_height: 40.0,
    });
    let build = || tabs.strip(6.0, |item, _| text(&item.label).size(80.0, 28.0));
    let snap = scene.render(build());

    assert_eq!(snap.get_all_by_role(SemanticsRole::TabList).len(), 1);
    let tab_nodes = snap.get_all_by_role(SemanticsRole::Tab);
    assert_eq!(tab_nodes.len(), 4);
    let problems = snap
        .get_by_role_and_label(SemanticsRole::Tab, "Problems")
        .expect("Problems tab");
    let disabled = snap
        .get_by_role_and_label(SemanticsRole::Tab, "Disabled")
        .expect("Disabled tab");
    let terminal = snap
        .get_by_role_and_label(SemanticsRole::Tab, "Terminal")
        .expect("Terminal tab");
    let logcat = snap
        .get_by_role_and_label(SemanticsRole::Tab, "Logcat")
        .expect("Logcat tab");
    assert_eq!(problems.state.selected, Some(true));
    assert!(disabled.state.disabled);
    assert_eq!(terminal.state.selected, Some(false));

    // Focus first tab via Tab, then rove with ArrowRight (skipping disabled), End, Home.
    scene.dispatch(key("Tab"));
    let first_id = problems.id;
    let third_id = terminal.id;
    let fourth_id = logcat.id;
    assert_eq!(scene.host.hit_targets.focused_id(), Some(first_id));

    // Focused Tab emits a 2px accent focus ring.
    let focused_snap = scene.render(build());
    assert!(
        focused_snap
            .display_list
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::RoundedBorder { width, .. } if (*width - 2.0).abs() < 1e-4)),
        "focused Tab must emit a 2px focus ring"
    );

    scene.dispatch(key("ArrowRight"));
    assert_eq!(
        scene.host.hit_targets.focused_id(),
        Some(third_id),
        "ArrowRight skips disabled tab"
    );
    scene.dispatch(key("End"));
    assert_eq!(scene.host.hit_targets.focused_id(), Some(fourth_id));
    scene.dispatch(key("Home"));
    assert_eq!(scene.host.hit_targets.focused_id(), Some(first_id));

    // Enter activates focused tab.
    let act = scene.dispatch(key("Enter"));
    assert_eq!(act.action.as_deref(), Some("problems"));
}

#[test]
fn dock_view_tab_key_handles_duplicate_basenames_dirty_dots_icons_and_focus_ring() {
    let (layout, _) = DockLayout::new(vec![
        "src/app/mod.rs".to_string(),
        "src/shell/mod.rs".to_string(),
    ]);
    let mut scene = TestScene::new(Constraints {
        max_width: 480.0,
        max_height: 240.0,
    });
    let build = || {
        dock(&layout, |path: &String| text(path.clone()))
            .titles(|path| path.rsplit('/').next().unwrap_or(path).to_string())
            .tab_key(|path| path.clone())
            .dirty(|path| path.ends_with("shell/mod.rs"))
            .icons(|_| Some("file".to_string()))
            .size(480.0, 240.0)
    };

    let snap = scene.render(build());
    assert_eq!(snap.get_all_by_role(SemanticsRole::TabList).len(), 1);
    let tabs = snap.get_all_by_role(SemanticsRole::Tab);
    assert_eq!(tabs.len(), 2);
    assert!(tabs.iter().all(|t| t.label == "mod.rs"));

    // Leading file icons and dirty dot are emitted in the display list.
    assert!(snap
        .display_list
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::Icon { name, .. } if name == "file")));
    assert!(snap
        .semantics
        .iter()
        .any(|n| n.label == "mod.rs (unsaved)"));

    // Focus first DockTab, rove right to second DockTab, verify 2px focus ring.
    scene.host.hit_targets.set_focus(Some(tabs[0].id));
    scene.dispatch(key("ArrowRight"));
    assert_eq!(scene.host.hit_targets.focused_id(), Some(tabs[1].id));
    let focused_snap = scene.render(build());
    assert!(focused_snap
        .display_list
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::RoundedBorder { width, .. } if (*width - 2.0).abs() < 1e-4)));
}

#[test]
fn focused_button_emits_two_px_focus_ring() {
    let mut scene = TestScene::new(Constraints {
        max_width: 240.0,
        max_height: 60.0,
    });
    let build = || button("Run").on_click_id("run");
    scene.render(build());
    scene.dispatch(key("Tab"));
    let snap = scene.render(build());
    assert!(snap
        .display_list
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::RoundedBorder { width, .. } if (*width - 2.0).abs() < 1e-4)));
}

#[test]
fn pointer_click_on_button_focuses_without_focus_visible_ring() {
    let mut scene = TestScene::new(Constraints {
        max_width: 240.0,
        max_height: 60.0,
    });
    let build = || button("Run").on_click_id("run");
    let snap = scene.render(build());
    let rect = snap
        .hit_targets
        .iter()
        .find(|t| t.action.as_deref() == Some("run"))
        .expect("button hit target")
        .rect;
    scene.dispatch(UiEvent::PointerDown {
        x: rect.x + rect.width * 0.5,
        y: rect.y + rect.height * 0.5,
    });
    assert!(scene.host.hit_targets.focused_id().is_some());
    assert!(!scene.host.hit_targets.focus_visible());
    let clicked_snap = scene.render(build());
    assert!(
        !clicked_snap
            .display_list
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::RoundedBorder { width, .. } if (*width - 2.0).abs() < 1e-4)),
        "mouse-clicking a button should not emit a keyboard focus ring"
    );
}
