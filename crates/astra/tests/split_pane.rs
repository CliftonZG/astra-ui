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

#[path = "split_pane/interaction.rs"]
mod interaction;
