//! Headless end-to-end tests for the resizable two-pane `SplitPane`.

use astra::prelude::*;
use astra::testing::TestScene;
use astra::widgets::{hsplit, split_pane, vsplit, DividerStyle, SplitOrientation};
use astra_platform::SemanticsRole;
use astra_render::Rect;

fn bounds(w: f32, h: f32) -> Constraints {
    Constraints {
        max_width: w,
        max_height: h,
    }
}

/// Finds the first `SplitDivider` hit target.
fn divider_rect(scene: &astra::testing::SceneSnapshot) -> Rect {
    divider_rects(scene)[0]
}

fn divider_rects(scene: &astra::testing::SceneSnapshot) -> Vec<Rect> {
    let splitter_ids: Vec<u64> = scene
        .semantics
        .iter()
        .filter(|n| n.role == SemanticsRole::Splitter)
        .map(|n| n.id)
        .collect();
    scene
        .hit_targets
        .iter()
        .filter(|t| splitter_ids.contains(&t.id))
        .map(|t| t.rect)
        .collect()
}

/// The two text panes, returned as `(leading_rect, trailing_rect)` by label.
fn pane_rects(scene: &astra::testing::SceneSnapshot, lead: &str, trail: &str) -> (Rect, Rect) {
    let find = |label: &str| {
        let id = scene
            .semantics
            .iter()
            .find(|n| n.label == label)
            .unwrap_or_else(|| panic!("missing pane {label}"))
            .id;
        scene
            .hit_targets
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.rect)
            // Text panes are not hit targets; fall back to the display list is not needed because
            // the harness exposes rects only for hit targets, so panes carry on_hover to appear.
            .unwrap_or_else(|| panic!("no rect for {label}"))
    };
    (find(lead), find(trail))
}

fn leading_pane() -> impl View {
    text("leading").on_hover_id("lead")
}

fn trailing_pane() -> impl View {
    text("trailing").on_hover_id("trail")
}

#[test]
fn two_panes_layout_at_ratio() {
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    let snap = scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.3)
            .size(1000.0, 600.0),
    );
    let (lead, trail) = pane_rects(&snap, "leading", "trailing");
    assert!(
        (lead.width - 300.0).abs() < 1.0,
        "leading ~30% = {}",
        lead.width
    );
    assert!(
        (lead.width + trail.width - 1000.0).abs() < 1.0,
        "panes sum to full extent"
    );
    // Divider handle is wider than the drawn 1px divider and overlaps the boundary.
    let handle = divider_rect(&snap);
    assert!(handle.width >= 8.0, "handle width {} >= 8", handle.width);
    let hc = handle.x + handle.width * 0.5;
    assert!((hc - 300.0).abs() < 1.0, "handle centered on boundary");
}

#[test]
fn retained_matches_fresh() {
    let mut edited = TestScene::new(bounds(1000.0, 600.0));
    edited.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.5)
            .size(1000.0, 600.0),
    );
    let snap_edit = edited.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.35)
            .size(1000.0, 600.0),
    );

    let mut fresh = TestScene::new(bounds(1000.0, 600.0));
    let snap_fresh = fresh.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.35)
            .size(1000.0, 600.0),
    );

    let (le, te) = pane_rects(&snap_edit, "leading", "trailing");
    let (lf, tf) = pane_rects(&snap_fresh, "leading", "trailing");
    assert_eq!(le, lf, "reconciled leading rect matches fresh mount");
    assert_eq!(te, tf, "reconciled trailing rect matches fresh mount");
    assert_eq!(divider_rect(&snap_edit), divider_rect(&snap_fresh));
}

#[test]
fn zoom_85_to_135_keeps_ratio() {
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.4)
            .fill_max_size(),
    );
    for scale in [0.85_f32, 1.0, 1.15, 1.35] {
        let w = 1000.0 * scale;
        let snap = scene.resize(bounds(w, 600.0)).unwrap();
        let (lead, _) = pane_rects(&snap, "leading", "trailing");
        let proportion = lead.width / w;
        assert!(
            (proportion - 0.4).abs() < 0.01,
            "ratio stays ~0.4 at scale {scale}: {proportion}"
        );
    }
}

#[test]
fn repeat_frame_zero_work() {
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.5)
            .size(1000.0, 600.0),
    );
    let second = scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.5)
            .size(1000.0, 600.0),
    );
    assert_eq!(
        second.profile.layouts_recomputed, 0,
        "no layout recompute on identical frame"
    );
    assert_eq!(
        second.profile.nodes_repainted, 0,
        "no repaint on identical frame"
    );
}

#[test]
fn vertical_split_lays_out_top_bottom() {
    let mut scene = TestScene::new(bounds(600.0, 800.0));
    let snap = scene.render(
        vsplit(
            text("top").on_hover_id("t"),
            text("bottom").on_hover_id("b"),
        )
        .ratio(0.25)
        .size(600.0, 800.0),
    );
    let (top, bottom) = pane_rects(&snap, "top", "bottom");
    assert!(
        (top.height - 200.0).abs() < 1.0,
        "top ~25% = {}",
        top.height
    );
    assert!((top.height + bottom.height - 800.0).abs() < 1.0);
}

#[test]
fn divider_accessibility() {
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    let snap = scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.5)
            .size(1000.0, 600.0),
    );
    let divider = snap
        .semantics
        .iter()
        .find(|n| n.role == SemanticsRole::Splitter)
        .expect("divider has Splitter role");
    assert!(!divider.label.is_empty(), "divider has a label");
    assert_eq!(
        divider.state.value.as_deref(),
        Some("0.5000"),
        "state reflects ratio"
    );
}

/// Returns the current leading pane width for an `hsplit` scene.
fn leading_width(scene: &TestScene) -> f32 {
    let id = scene
        .host
        .semantics
        .iter()
        .find(|(_, n)| n.label == "leading")
        .map(|(id, _)| *id)
        .unwrap();
    scene
        .host
        .hit_targets
        .targets()
        .iter()
        .find(|t| t.id == id)
        .unwrap()
        .rect
        .width
}

fn divider_value(scene: &TestScene) -> String {
    scene
        .host
        .semantics
        .iter()
        .find(|(_, n)| n.role == SemanticsRole::Splitter)
        .and_then(|(_, n)| n.state.value.clone())
        .unwrap()
}

#[test]
fn drag_changes_ratio_and_relayouts() {
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    let snap = scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.5)
            .fill_max_size(),
    );
    let handle = divider_rect(&snap);
    let cx = handle.x + handle.width * 0.5;
    let cy = handle.y + handle.height * 0.5;
    assert!((leading_width(&scene) - 500.0).abs() < 1.0);

    scene.dispatch(UiEvent::PointerDown { x: cx, y: cy });
    scene.dispatch(UiEvent::PointerMove {
        x: cx + 200.0,
        y: cy,
    });
    assert!(
        (leading_width(&scene) - 700.0).abs() < 2.0,
        "drag moved boundary"
    );
    let out = scene.dispatch(UiEvent::PointerUp);
    assert!(out.handled, "pointer up ends capture");
    // After release, a further move does nothing.
    scene.dispatch(UiEvent::PointerMove {
        x: cx + 400.0,
        y: cy,
    });
    assert!(
        (leading_width(&scene) - 700.0).abs() < 2.0,
        "no drag after release"
    );
}

#[test]
fn drag_clamps_at_bounds_and_min_extents() {
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    let snap = scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.5)
            .min_extents(200.0, 300.0)
            .fill_max_size(),
    );
    let handle = divider_rect(&snap);
    let cy = handle.y + handle.height * 0.5;
    let cx = handle.x + handle.width * 0.5;
    scene.dispatch(UiEvent::PointerDown { x: cx, y: cy });
    // Drag far right: trailing must keep >= 300px, so leading clamps to 700.
    scene.dispatch(UiEvent::PointerMove {
        x: cx + 900.0,
        y: cy,
    });
    assert!(
        (leading_width(&scene) - 700.0).abs() < 2.0,
        "clamped by trailing min"
    );
    // Drag far left: leading must keep >= 200px.
    scene.dispatch(UiEvent::PointerMove {
        x: cx - 900.0,
        y: cy,
    });
    assert!(
        (leading_width(&scene) - 200.0).abs() < 2.0,
        "clamped by leading min"
    );
    scene.dispatch(UiEvent::PointerUp);
}

#[test]
fn escape_cancels_drag_restores_ratio() {
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    let snap = scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.4)
            .fill_max_size(),
    );
    let handle = divider_rect(&snap);
    let cx = handle.x + handle.width * 0.5;
    let cy = handle.y + handle.height * 0.5;
    scene.dispatch(UiEvent::PointerDown { x: cx, y: cy });
    scene.dispatch(UiEvent::PointerMove {
        x: cx + 150.0,
        y: cy,
    });
    assert!((leading_width(&scene) - 550.0).abs() < 2.0);
    scene.dispatch(UiEvent::KeyDown {
        key: "Escape".into(),
        mods: Default::default(),
    });
    assert!(
        (leading_width(&scene) - 400.0).abs() < 2.0,
        "Escape restores pre-drag ratio"
    );
}

#[test]
fn keyboard_resize_steps_ratio_horizontal_and_vertical() {
    // Horizontal: focus divider, ArrowRight grows leading.
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    let snap = scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.5)
            .keyboard_step(0.1)
            .fill_max_size(),
    );
    let handle = divider_rect(&snap);
    scene.dispatch(UiEvent::PointerDown {
        x: handle.x + handle.width * 0.5,
        y: handle.y + handle.height * 0.5,
    });
    scene.dispatch(UiEvent::PointerUp);
    scene.dispatch(UiEvent::KeyDown {
        key: "ArrowRight".into(),
        mods: Default::default(),
    });
    assert!(
        (leading_width(&scene) - 600.0).abs() < 2.0,
        "ArrowRight +10%"
    );
    scene.dispatch(UiEvent::KeyDown {
        key: "ArrowLeft".into(),
        mods: Default::default(),
    });
    scene.dispatch(UiEvent::KeyDown {
        key: "ArrowLeft".into(),
        mods: Default::default(),
    });
    assert!(
        (leading_width(&scene) - 400.0).abs() < 2.0,
        "two ArrowLeft -20%"
    );

    // Vertical: ArrowDown grows top pane.
    let mut vscene = TestScene::new(bounds(600.0, 1000.0));
    let vsnap = vscene.render(
        vsplit(
            text("top").on_hover_id("t"),
            text("bottom").on_hover_id("b"),
        )
        .ratio(0.5)
        .keyboard_step(0.1)
        .fill_max_size(),
    );
    let vhandle = vsnap
        .hit_targets
        .iter()
        .find(|t| {
            vsnap
                .semantics
                .iter()
                .any(|n| n.id == t.id && n.role == SemanticsRole::Splitter)
        })
        .unwrap()
        .rect;
    vscene.dispatch(UiEvent::PointerDown {
        x: vhandle.x + vhandle.width * 0.5,
        y: vhandle.y + vhandle.height * 0.5,
    });
    vscene.dispatch(UiEvent::PointerUp);
    vscene.dispatch(UiEvent::KeyDown {
        key: "ArrowDown".into(),
        mods: Default::default(),
    });
    let top_id = vscene
        .host
        .semantics
        .iter()
        .find(|(_, n)| n.label == "top")
        .map(|(id, _)| *id)
        .unwrap();
    let top_h = vscene
        .host
        .hit_targets
        .targets()
        .iter()
        .find(|t| t.id == top_id)
        .unwrap()
        .rect
        .height;
    assert!((top_h - 600.0).abs() < 2.0, "ArrowDown grows top pane +10%");
}

#[test]
fn home_end_jump_to_bounds() {
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    let snap = scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.5)
            .fill_max_size(),
    );
    let handle = divider_rect(&snap);
    scene.dispatch(UiEvent::PointerDown {
        x: handle.x + handle.width * 0.5,
        y: handle.y + handle.height * 0.5,
    });
    scene.dispatch(UiEvent::PointerUp);
    scene.dispatch(UiEvent::KeyDown {
        key: "Home".into(),
        mods: Default::default(),
    });
    assert!(
        (leading_width(&scene) - 100.0).abs() < 2.0,
        "Home jumps to min_ratio 0.1"
    );
    scene.dispatch(UiEvent::KeyDown {
        key: "End".into(),
        mods: Default::default(),
    });
    assert!(
        (leading_width(&scene) - 900.0).abs() < 2.0,
        "End jumps to max_ratio 0.9"
    );
}

#[test]
fn rtl_horizontal_mirrors_movement() {
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    scene
        .host
        .resource_env
        .set_direction(Some(astra_platform::LayoutDirection::Rtl));
    let snap = scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.5)
            .fill_max_size(),
    );
    // Under RTL the leading pane sits on the right.
    let (lead, _) = pane_rects(&snap, "leading", "trailing");
    assert!((lead.x - 500.0).abs() < 2.0, "leading on right in RTL");
    let handle = divider_rect(&snap);
    let cx = handle.x + handle.width * 0.5;
    let cy = handle.y + handle.height * 0.5;
    scene.dispatch(UiEvent::PointerDown { x: cx, y: cy });
    // A rightward pointer move shrinks the leading pane under RTL (mirrored).
    scene.dispatch(UiEvent::PointerMove {
        x: cx + 200.0,
        y: cy,
    });
    assert!(
        (leading_width(&scene) - 300.0).abs() < 3.0,
        "rightward drag mirrors under RTL"
    );
    scene.dispatch(UiEvent::PointerUp);
}

#[test]
fn on_resize_emits_on_change_only() {
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    let snap = scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.5)
            .min_extents(0.0, 300.0)
            .on_resize_id("pane_resized")
            .fill_max_size(),
    );
    let handle = divider_rect(&snap);
    let cx = handle.x + handle.width * 0.5;
    let cy = handle.y + handle.height * 0.5;
    scene.dispatch(UiEvent::PointerDown { x: cx, y: cy });
    let moved = scene.dispatch(UiEvent::PointerMove {
        x: cx + 100.0,
        y: cy,
    });
    assert_eq!(
        moved.action.as_deref(),
        Some("pane_resized"),
        "emits on change"
    );
    // Idle move to same position: no change, no action, zero work.
    let idle = scene.dispatch(UiEvent::PointerMove {
        x: cx + 100.0,
        y: cy,
    });
    assert_eq!(idle.action, None, "unchanged ratio emits nothing");
    assert!(!idle.needs_redraw, "idle frame does no work");
    // Pin against the trailing clamp bound (leading max 700): further right emits nothing.
    scene.dispatch(UiEvent::PointerMove {
        x: cx + 200.0,
        y: cy,
    }); // reaches 700 boundary (change)
    let pinned = scene.dispatch(UiEvent::PointerMove {
        x: cx + 400.0,
        y: cy,
    });
    assert_eq!(pinned.action, None, "pinned at clamp bound emits nothing");
    assert!(!pinned.needs_redraw);
    scene.dispatch(UiEvent::PointerUp);
}

#[test]
fn divider_increment_decrement_steps_ratio() {
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.5)
            .keyboard_step(0.1)
            .fill_max_size(),
    );
    let divider_id = scene
        .host
        .semantics
        .iter()
        .find(|(_, n)| n.role == SemanticsRole::Splitter)
        .map(|(id, _)| *id)
        .unwrap();
    let out = scene
        .host
        .dispatch_accessibility_action(divider_id, astra_platform::AccessibilityAction::Increment);
    assert!(out.handled);
    scene.host.refresh(bounds(1000.0, 600.0));
    assert!(
        (leading_width(&scene) - 600.0).abs() < 2.0,
        "Increment grows leading +10%"
    );
    assert_eq!(divider_value(&scene), "0.6000");
    scene
        .host
        .dispatch_accessibility_action(divider_id, astra_platform::AccessibilityAction::Decrement);
    scene.host.refresh(bounds(1000.0, 600.0));
    assert!(
        (leading_width(&scene) - 500.0).abs() < 2.0,
        "Decrement shrinks leading -10%"
    );
}

#[test]
fn nested_split_isolated() {
    // Outer horizontal split; trailing pane is an inner vertical split.
    let mut scene = TestScene::new(bounds(1000.0, 800.0));
    let snap = scene.render(
        hsplit(
            text("outer_leading").on_hover_id("ol"),
            vsplit(
                text("inner_top").on_hover_id("it"),
                text("inner_bottom").on_hover_id("ib"),
            )
            .ratio(0.5),
        )
        .ratio(0.5)
        .fill_max_size(),
    );
    // Two distinct dividers, each its own Splitter node.
    let dividers = divider_rects(&snap);
    assert_eq!(dividers.len(), 2, "two dividers");
    let splitter_ids: Vec<u64> = snap
        .semantics
        .iter()
        .filter(|n| n.role == SemanticsRole::Splitter)
        .map(|n| n.id)
        .collect();
    assert_eq!(splitter_ids.len(), 2);

    let outer_divider = dividers.iter().find(|r| r.height > 700.0).copied().unwrap();
    let inner_divider = dividers
        .iter()
        .find(|r| r.width < 600.0 && r.height < 100.0)
        .copied()
        .unwrap();

    let record = |scene: &TestScene, label: &str| -> Rect {
        let id = scene
            .host
            .semantics
            .iter()
            .find(|(_, n)| n.label == label)
            .map(|(id, _)| *id)
            .unwrap();
        scene
            .host
            .hit_targets
            .targets()
            .iter()
            .find(|t| t.id == id)
            .unwrap()
            .rect
    };
    let outer_leading_before = record(&scene, "outer_leading");
    let inner_top_before = record(&scene, "inner_top");

    // Drag the inner (vertical) divider: only inner child rects change.
    let icx = inner_divider.x + inner_divider.width * 0.5;
    let icy = inner_divider.y + inner_divider.height * 0.5;
    scene.dispatch(UiEvent::PointerDown { x: icx, y: icy });
    scene.dispatch(UiEvent::PointerMove {
        x: icx,
        y: icy + 150.0,
    });
    scene.dispatch(UiEvent::PointerUp);
    assert_eq!(
        record(&scene, "outer_leading"),
        outer_leading_before,
        "outer untouched by inner drag"
    );
    assert_ne!(
        record(&scene, "inner_top"),
        inner_top_before,
        "inner changed"
    );

    // Drag the outer divider: outer child rects change, inner ratio preserved.
    let inner_top_after_inner = record(&scene, "inner_top");
    let ocx = outer_divider.x + outer_divider.width * 0.5;
    let ocy = outer_divider.y + outer_divider.height * 0.5;
    scene.dispatch(UiEvent::PointerDown { x: ocx, y: ocy });
    scene.dispatch(UiEvent::PointerMove {
        x: ocx - 150.0,
        y: ocy,
    });
    scene.dispatch(UiEvent::PointerUp);
    let outer_leading_after = record(&scene, "outer_leading");
    assert_ne!(
        outer_leading_after, outer_leading_before,
        "outer divider moved outer panes"
    );
    // Inner split ratio (top height / inner height) stays ~0.5.
    let inner_top_now = record(&scene, "inner_top");
    let inner_bottom_now = record(&scene, "inner_bottom");
    let inner_h = inner_top_now.height + inner_bottom_now.height;
    assert!(
        (inner_top_now.height / inner_h
            - inner_top_after_inner.height
                / (inner_top_after_inner.height + record(&scene, "inner_bottom").height))
            .abs()
            < 0.02,
        "inner ratio preserved"
    );
}

#[test]
fn unmount_clears_dragging_split_id() {
    let mut scene = TestScene::new(bounds(1000.0, 600.0));
    let snap = scene.render(
        hsplit(leading_pane(), trailing_pane())
            .ratio(0.5)
            .fill_max_size()
            .key("split"),
    );
    let handle = divider_rect(&snap);
    scene.dispatch(UiEvent::PointerDown {
        x: handle.x + handle.width * 0.5,
        y: handle.y + handle.height * 0.5,
    });
    assert!(scene.host.is_dragging_split(), "drag captured");
    // Reconcile to a tree without the SplitPane (keyed removal).
    scene.render(text("replaced").key("other"));
    assert!(
        !scene.host.is_dragging_split(),
        "drag state cleared on unmount"
    );
}

#[test]
fn dynamic_orientation_builder() {
    let mut scene = TestScene::new(bounds(800.0, 600.0));
    let snap = scene.render(
        split_pane(
            SplitOrientation::Vertical,
            text("a").on_hover_id("a"),
            text("b").on_hover_id("b"),
        )
        .divider(DividerStyle {
            thickness: 2.0,
            handle: 10.0,
        })
        .size(800.0, 600.0),
    );
    let handle = divider_rect(&snap);
    assert!(handle.height >= 10.0, "handle honors custom size");
}
