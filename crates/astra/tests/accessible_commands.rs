//! Headless end-to-end tests for the unified, enabled-aware accessible command path.
//!
//! Pointer press, `Enter`/`Space`, and `AccessibilityAction::Press` must all resolve the same
//! action through `resolve_activation`; disabled controls are inert to all three, skipped by
//! `Tab`, and announced `disabled`; custom clickable containers report an explicit role/label.

use astra::events::KeyMods;
use astra::prelude::*;
use astra::testing::{SceneSnapshot, TestScene};
use astra::widgets::SemanticsRoleTag;
use astra_platform::{AccessibilityAction, SemanticsRole};

fn bounds(w: f32, h: f32) -> Constraints {
    Constraints {
        max_width: w,
        max_height: h,
    }
}

fn key(name: &str) -> UiEvent {
    UiEvent::KeyDown {
        key: name.to_owned(),
        mods: KeyMods::default(),
    }
}

/// Semantic node id for the first node with `label`.
fn id_for_label(snap: &SceneSnapshot, label: &str) -> u64 {
    snap.semantics
        .iter()
        .find(|n| n.label == label)
        .unwrap_or_else(|| panic!("missing semantics node {label}"))
        .id
}

/// A custom clickable container declaring an explicit role and accessible label.
fn grid_toggle() -> impl View {
    container(text("Grid"))
        .on_click_id("toggle")
        .role(SemanticsRoleTag::Button)
        .a11y_label("Toggle grid view")
        .size(120., 40.)
}

#[test]
fn one_action_three_inputs() {
    let mut scene = TestScene::new(bounds(320., 120.));
    let snap = scene.render(grid_toggle());
    let id = id_for_label(&snap, "Toggle grid view");

    // Pointer press.
    assert_eq!(
        scene.click_action("toggle").unwrap().action.as_deref(),
        Some("toggle"),
        "pointer press should resolve the action"
    );

    // Focus the control, then Enter / Space.
    scene
        .host
        .dispatch_accessibility_action(id, AccessibilityAction::Focus);
    assert_eq!(
        scene.dispatch(key("Enter")).action.as_deref(),
        Some("toggle"),
        "Enter should resolve the same action"
    );
    assert_eq!(
        scene.dispatch(key(" ")).action.as_deref(),
        Some("toggle"),
        "Space should resolve the same action"
    );

    // Accessibility press.
    assert_eq!(
        scene
            .host
            .dispatch_accessibility_action(id, AccessibilityAction::Press)
            .action
            .as_deref(),
        Some("toggle"),
        "AccessibilityAction::Press should resolve the same action"
    );
}

#[test]
fn disabled_ignores_all_three_and_is_announced_disabled() {
    let mut scene = TestScene::new(bounds(320., 120.));
    let snap = scene.render(grid_toggle().disabled(true));
    let id = id_for_label(&snap, "Toggle grid view");

    // Pointer press is swallowed but yields no action.
    assert_eq!(
        scene.click_action("toggle").unwrap().action,
        None,
        "disabled pointer press must not activate"
    );

    // Accessibility focus is refused, so Enter/Space cannot land on it either.
    let focus = scene
        .host
        .dispatch_accessibility_action(id, AccessibilityAction::Focus);
    assert!(!focus.handled, "focusing a disabled control is refused");
    assert_eq!(scene.host.hit_targets.focused_id(), None);

    assert_eq!(scene.dispatch(key("Enter")).action, None);
    assert_eq!(scene.dispatch(key(" ")).action, None);

    // Accessibility press is inert.
    assert_eq!(
        scene
            .host
            .dispatch_accessibility_action(id, AccessibilityAction::Press)
            .action,
        None
    );

    // Still emitted with disabled = true so assistive tech can announce it.
    let node = scene
        .render(grid_toggle().disabled(true))
        .semantics
        .into_iter()
        .find(|n| n.id == id)
        .unwrap();
    assert!(
        node.state.disabled,
        "disabled control must report disabled = true"
    );

    // Absent from the focusable (Tab) set.
    let focusable_disabled = scene
        .host
        .hit_targets
        .targets()
        .iter()
        .any(|t| t.id == id && t.focusable && t.enabled);
    assert!(
        !focusable_disabled,
        "disabled control must not be Tab-focusable"
    );
}

#[test]
fn custom_container_reports_explicit_role_and_label() {
    let mut scene = TestScene::new(bounds(320., 120.));
    let snap = scene.render(grid_toggle());
    let node = snap
        .get_by_role_and_label(SemanticsRole::Button, "Toggle grid view")
        .expect("custom container should report Button + label, not Group");
    assert_eq!(node.role, SemanticsRole::Button);
    assert_eq!(node.label, "Toggle grid view");
}

#[test]
fn tab_traversal_skips_disabled() {
    let mut scene = TestScene::new(bounds(480., 80.));
    let row = hstack(8.)
        .push(
            container(text("A"))
                .on_click_id("a")
                .role(SemanticsRoleTag::Button)
                .a11y_label("A")
                .size(100., 40.),
        )
        .push(
            container(text("B"))
                .on_click_id("b")
                .role(SemanticsRoleTag::Button)
                .a11y_label("B")
                .disabled(true)
                .size(100., 40.),
        )
        .push(
            container(text("C"))
                .on_click_id("c")
                .role(SemanticsRoleTag::Button)
                .a11y_label("C")
                .size(100., 40.),
        );
    let snap = scene.render(row);
    let (id_a, id_c) = (id_for_label(&snap, "A"), id_for_label(&snap, "C"));

    // Tab cycles only the two enabled controls, wrapping back to the first.
    scene.dispatch(key("Tab"));
    assert_eq!(scene.host.hit_targets.focused_id(), Some(id_a));
    scene.dispatch(key("Tab"));
    assert_eq!(
        scene.host.hit_targets.focused_id(),
        Some(id_c),
        "Tab must skip the disabled middle control"
    );
    scene.dispatch(key("Tab"));
    assert_eq!(
        scene.host.hit_targets.focused_id(),
        Some(id_a),
        "Tab wraps around"
    );

    // Shift+Tab mirrors it.
    let shift_tab = UiEvent::KeyDown {
        key: "Tab".to_owned(),
        mods: KeyMods {
            shift: true,
            ..KeyMods::default()
        },
    };
    scene.dispatch(shift_tab.clone());
    assert_eq!(scene.host.hit_targets.focused_id(), Some(id_c));
    scene.dispatch(shift_tab);
    assert_eq!(scene.host.hit_targets.focused_id(), Some(id_a));
}

#[test]
fn zero_work_repeat_frame() {
    let mut scene = TestScene::new(bounds(360., 160.));
    let build = || {
        vstack(8.).push(grid_toggle()).push(
            container(text("Busy"))
                .on_click_id("busy")
                .role(SemanticsRoleTag::Button)
                .a11y_label("Busy")
                .disabled(true)
                .size(120., 40.),
        )
    };
    scene.render(build());
    let repeat = scene.render(build());
    assert_eq!(
        repeat.reconcile.patched, 0,
        "identical frame must patch nothing"
    );
    assert_eq!(
        repeat.profile.nodes_repainted, 0,
        "identical frame must repaint nothing"
    );
    assert_eq!(
        repeat.profile.layouts_recomputed, 0,
        "identical frame must recompute no layout"
    );
}

#[test]
fn existing_controls_unaffected() {
    let mut scene = TestScene::new(bounds(360., 200.));
    let snap = scene.render(
        vstack(8.)
            .push(button("Save").on_click_id("save"))
            .push(checkbox("A", true))
            .push(switch("B", true)),
    );

    // Built-in roles are preserved.
    assert!(snap
        .get_all_by_role(SemanticsRole::Button)
        .iter()
        .any(|n| n.label == "Save"));
    assert!(!snap.get_all_by_role(SemanticsRole::Checkbox).is_empty());
    assert!(!snap.get_all_by_role(SemanticsRole::Switch).is_empty());

    // Pointer activation of the button still works.
    assert_eq!(
        scene.click_action("save").unwrap().action.as_deref(),
        Some("save")
    );
    // Label-based click of the switch still resolves a hit target.
    let switch = snap
        .get_by_role_and_label(SemanticsRole::Switch, "B")
        .unwrap();
    assert_eq!(switch.state.checked, Some(true));
    assert!(scene.click_label("B").is_some());
}

#[test]
fn selected_and_checked_are_distinct_states() {
    // Regression: `.selected()` must surface as aria-selected (state.selected), NOT aria-checked
    // (state.checked). Conflating them makes a selected tab announce as "checked" and prevents a
    // checkable inside a selected row from being distinguished.
    let mut scene = TestScene::new(bounds(320., 120.));
    let tab = container(text("Overview"))
        .on_click_id("tab.overview")
        .role(SemanticsRoleTag::Tab)
        .a11y_label("Overview")
        .selected(true)
        .size(120., 40.);
    let snap = scene.render(tab);
    let node = snap
        .semantics
        .iter()
        .find(|n| n.label == "Overview")
        .expect("the tab should expose a semantic node");
    assert_eq!(
        node.state.selected,
        Some(true),
        "selected must surface as aria-selected"
    );
    assert_eq!(
        node.state.checked, None,
        "selection must not set the checked (aria-checked) state"
    );
}

#[test]
fn selected_state_toggles_with_one_patch() {
    let mut scene = TestScene::new(bounds(320., 120.));
    let selected = |on: bool| {
        container(text("Bold"))
            .on_click_id("bold")
            .role(SemanticsRoleTag::Checkbox)
            .a11y_label("Bold")
            .selected(on)
            .size(120., 40.)
    };
    let snap = scene.render(selected(true));
    let id = id_for_label(&snap, "Bold");
    // `.selected(..)` surfaces as SemanticsState.selected (aria-selected), NOT .checked:
    // checkedness (aria-checked) is reserved for checkbox/switch/toggle value state.
    assert_eq!(
        snap.semantics
            .iter()
            .find(|n| n.id == id)
            .unwrap()
            .state
            .selected,
        Some(true)
    );

    let snap = scene.render(selected(false));
    assert_eq!(
        snap.reconcile.patched, 1,
        "toggling selected is exactly one patch"
    );
    assert_eq!(
        snap.semantics
            .iter()
            .find(|n| n.id == id)
            .unwrap()
            .state
            .selected,
        Some(false)
    );
}
