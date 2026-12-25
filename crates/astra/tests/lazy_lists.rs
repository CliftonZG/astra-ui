use astra::host::DeclarativeHost;
use astra::platform::{AccessibilityAction, LayoutDirection};
use astra::prelude::*;
use astra::testing::TestScene;
use astra::text_input::TextInputEvent;
use astra::widgets::{ExtentCache, LazyListController, LazyMetrics};
use std::cell::Cell;
use std::rc::Rc;

fn viewport_bounds() -> Constraints {
    Constraints {
        max_width: 320.,
        max_height: 160.,
    }
}

#[test]
fn lazy_column_bounds_materialization_for_100k_items_and_reuses_unchanged_frames() {
    let built = Rc::new(Cell::new(0usize));
    let mut ctrl = LazyListController::new("feed");
    ctrl.set_offset(50_000. * 32.);
    let keys: Vec<String> = (0..100_000).map(|i| format!("item-{i}")).collect();
    let mut scene = TestScene::new(viewport_bounds());

    let build = |ctrl: &mut LazyListController| {
        let count = Rc::clone(&built);
        lazy_column(320., 160., keys.len(), 32.)
            .overscan(2)
            .items_keyed(
                ctrl,
                |i| keys[i].clone(),
                |k| k.strip_prefix("item-")?.parse().ok(),
                move |i| {
                    count.set(count.get() + 1);
                    button(format!("Row {i}"))
                        .size(300., 32.)
                        .on_click_id(format!("row-{i}"))
                },
            )
    };

    let first = scene.render(build(&mut ctrl));
    assert_eq!(scene.host.scroll_offset("feed").1, 50_000. * 32.);
    // 160 / 32 = 5 visible + 1 rounding + 2*2 overscan => well under 16 rows out of 100,000.
    assert!(
        built.get() <= 12,
        "expected bounded build count, got {}",
        built.get()
    );
    assert!(first
        .hit_targets
        .iter()
        .any(|t| t.action.as_deref() == Some("row-50000")));
    assert!(!first
        .hit_targets
        .iter()
        .any(|t| t.action.as_deref() == Some("row-0")));

    // Repeated unchanged frame does zero layout and zero paint work.
    let repeat = scene.render(build(&mut ctrl));
    assert_eq!(repeat.profile.layouts_recomputed, 0);
    assert_eq!(repeat.profile.nodes_repainted, 0);
    assert!(!repeat.reconcile.remounted);

    // Row 50000 sits at the top of the viewport; clicking it hits row-50000.
    let row = scene
        .host
        .hit_targets
        .target_by_action("row-50000")
        .unwrap()
        .rect;
    assert!((row.y - 0.0).abs() < 0.1, "got {row:?}");
    assert_eq!(
        scene.click_action("row-50000").unwrap().action.as_deref(),
        Some("row-50000")
    );
}

#[test]
fn prepend_above_viewport_anchors_top_key_and_intra_row_offset() {
    let mut keys: Vec<String> = (0..60).map(|i| format!("msg-{i}")).collect();
    let mut ctrl = LazyListController::new("messages");
    ctrl.set_offset(10. * 40. + 14.); // msg-10 shifted 14px above top edge
    let bounds = Constraints {
        max_width: 320.,
        max_height: 160.,
    };
    let mut scene = TestScene::new(bounds);

    let render_list = |scene: &mut TestScene, ctrl: &mut LazyListController, keys: &[String]| {
        scene.render(
            lazy_column(320., 160., keys.len(), 40.)
                .overscan(1)
                .items_keyed(
                    ctrl,
                    |i| keys[i].clone(),
                    |k| keys.iter().position(|x| x == k),
                    |i| {
                        text(keys[i].clone())
                            .size(300., 40.)
                            .on_click_id(keys[i].clone())
                    },
                ),
        )
    };

    render_list(&mut scene, &mut ctrl, &keys);
    let before_rect = scene
        .host
        .hit_targets
        .target_by_action("msg-11")
        .unwrap()
        .rect;
    let before_id = scene
        .host
        .hit_targets
        .target_by_action("msg-11")
        .unwrap()
        .id;

    // Prepend 15 new items above the viewport.
    let mut prepended: Vec<String> = (0..15).map(|i| format!("new-{i}")).collect();
    prepended.append(&mut keys);
    keys = prepended;

    let after = render_list(&mut scene, &mut ctrl, &keys);
    assert!(!after.reconcile.remounted);
    let after_target = scene.host.hit_targets.target_by_action("msg-11").unwrap();
    assert_eq!(after_target.id, before_id);
    assert!(
        (after_target.rect.y - before_rect.y).abs() < 0.1,
        "expected msg-11 anchored at y={}, got y={}",
        before_rect.y,
        after_target.rect.y
    );
    assert!((scene.host.scroll_offset("messages").1 - (25. * 40. + 14.)).abs() < 0.1);
}

#[test]
fn pinned_and_focused_rows_survive_offscreen_scroll_and_dispose_when_released() {
    let keys: Vec<String> = (0..200).map(|i| format!("note-{i}")).collect();
    let mut ctrl = LazyListController::new("notes");
    let bounds = Constraints {
        max_width: 320.,
        max_height: 120.,
    };
    let mut scene = TestScene::new(bounds);

    let render_notes = |scene: &mut TestScene, ctrl: &mut LazyListController| {
        scene.render(
            lazy_column(320., 120., keys.len(), 36.)
                .overscan(1)
                .scroll_id("notes")
                .items_keyed(
                    ctrl,
                    |i| keys[i].clone(),
                    |k| k.strip_prefix("note-")?.parse().ok(),
                    |i| {
                        text_field(format!("Note {i}"))
                            .size(280., 36.)
                            .field_id(keys[i].clone())
                            .on_click_id(keys[i].clone())
                    },
                ),
        )
    };

    render_notes(&mut scene, &mut ctrl);
    let note1_id = scene
        .host
        .hit_targets
        .targets()
        .iter()
        .find(|t| t.action.as_deref() == Some("note-1"))
        .unwrap()
        .id;
    scene.host.hit_targets.set_focus(Some(note1_id));
    scene.dispatch(UiEvent::Text(TextInputEvent::Insert("keep me".into())));
    scene.dispatch(UiEvent::Text(TextInputEvent::MoveWordLeft { extend: true }));
    scene.dispatch(UiEvent::Text(TextInputEvent::ImePreedit(Some(
        "かな".into(),
    ))));

    // Pin note-1, scroll far away to row 150.
    ctrl.pin_key("note-1");
    ctrl.focused_index = Some(1);
    ctrl.focused_key = Some("note-1".into());
    ctrl.set_offset(150. * 36.);
    render_notes(&mut scene, &mut ctrl);

    // Pinned offscreen row kept its exact node ID, draft, selection, focus, and IME preedit.
    assert_eq!(scene.host.hit_targets.focused_id(), Some(note1_id));
    let state = scene.host.text_states.get(&note1_id).unwrap();
    assert_eq!(state.text, "keep me");
    assert_eq!(state.selected_text(), Some("me"));
    assert_eq!(state.ime_preedit.as_deref(), Some("かな"));
    assert!(!scene
        .host
        .hit_targets
        .targets()
        .iter()
        .any(|t| t.action.as_deref() == Some("note-1"))); // clipped outside viewport

    // Releasing pin and focus while offscreen disposes its retained state.
    ctrl.unpin_key("note-1");
    ctrl.focused_index = None;
    ctrl.focused_key = None;
    render_notes(&mut scene, &mut ctrl);
    assert!(!scene.host.text_states.contains_key(&note1_id));
    assert_eq!(scene.host.hit_targets.focused_id(), None);
}

#[test]
fn lazy_row_mirrors_in_rtl_and_keyboard_and_a11y_scroll_to_offscreen_indices() {
    let keys: Vec<String> = (0..50).map(|i| format!("tab-{i}")).collect();
    let mut ctrl = LazyListController::new("tabs");
    let metrics = LazyMetrics::new(keys.len(), 80., 8., 240.);
    let bounds = Constraints {
        max_width: 240.,
        max_height: 60.,
    };

    let render_row = |host: &mut DeclarativeHost, ctrl: &mut LazyListController| {
        host.reconcile(
            lazy_row(240., 60., keys.len(), 80.)
                .spacing(8.)
                .overscan(1)
                .scroll_id("tabs")
                .items_keyed(
                    ctrl,
                    |i| keys[i].clone(),
                    |k| k.strip_prefix("tab-")?.parse().ok(),
                    |i| {
                        button(format!("T{i}"))
                            .size(80., 40.)
                            .on_click_id(keys[i].clone())
                    },
                ),
            bounds,
        );
        host.sync_lazy_controller(ctrl);
    };

    // LTR ordering: tab-0 starts on the left, tab-1 sits to its right.
    let mut ltr = DeclarativeHost::default();
    render_row(&mut ltr, &mut ctrl);
    let ltr0 = ltr.hit_targets.target_by_action("tab-0").unwrap().rect;
    let ltr1 = ltr.hit_targets.target_by_action("tab-1").unwrap().rect;
    assert!((ltr0.x - 0.0).abs() < 0.1);
    assert!((ltr1.x - 88.0).abs() < 0.1);

    // Keyboard End jumps to last item and scrolls it into view.
    let moved = ctrl.handle_key("End", true, false, metrics, |i| keys[i].clone());
    assert_eq!(moved, Some(49));
    render_row(&mut ltr, &mut ctrl);
    assert!(ltr.hit_targets.target_by_action("tab-49").is_some());

    // Accessibility ScrollToIndex brings an offscreen item into view.
    let (&list_id, _) = ltr
        .semantics
        .iter()
        .find(|(_, node)| node.role == astra::platform::SemanticsRole::List)
        .expect("LazyRow should expose SemanticsRole::List");
    assert_eq!(
        ltr.hit_targets
            .targets()
            .iter()
            .find(|t| t.scrollable)
            .map(|t| t.id),
        Some(list_id)
    );
    let outcome = ltr.dispatch_accessibility_action(list_id, AccessibilityAction::ScrollToIndex(5));
    assert!(outcome.handled && outcome.needs_redraw);
    ltr.sync_lazy_controller(&mut ctrl);
    assert!((ctrl.offset() - 5. * 88.).abs() < 0.1);

    // RTL ordering: tab-0 starts flush right, tab-1 sits to its left.
    let mut rtl_ctrl = LazyListController::new("tabs");
    let mut rtl = DeclarativeHost::default();
    rtl.set_layout_direction(Some(LayoutDirection::Rtl));
    render_row(&mut rtl, &mut rtl_ctrl);
    let rtl0 = rtl.hit_targets.target_by_action("tab-0").unwrap().rect;
    let rtl1 = rtl.hit_targets.target_by_action("tab-1").unwrap().rect;
    assert!((rtl0.x - 160.0).abs() < 0.1, "got {rtl0:?}");
    assert!((rtl1.x - 72.0).abs() < 0.1, "got {rtl1:?}");
    assert!(rtl0.x > rtl1.x);

    // RTL ArrowLeft advances forward in reading order (index 0 -> 1).
    rtl_ctrl.focus_index(0, metrics, |i| keys[i].clone());
    assert_eq!(
        rtl_ctrl.handle_key("ArrowLeft", true, true, metrics, |i| keys[i].clone()),
        Some(1)
    );
}

#[test]
fn extent_cache_prepend_anchoring_with_mixed_heights_and_zero_work_repeats() {
    let mut keys: Vec<String> = (0..30).map(|i| format!("row-{i}")).collect();
    let height_for = |key: &str| -> f32 {
        let idx: usize = key
            .strip_prefix("row-")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if idx.is_multiple_of(3) {
            64.0
        } else {
            32.0
        }
    };

    let mut cache = ExtentCache::new(40.0, 4.0);
    for key in &keys {
        assert!(cache.record_measured(key, None, height_for(key)));
    }
    let rev_before = cache.revision();
    // Re-recording within epsilon must not bump revision or trigger dirty work.
    assert!(!cache.record_measured("row-12", None, height_for("row-12") + 0.25));
    assert_eq!(cache.revision(), rev_before);

    cache.ensure_prefix_offsets(keys.len(), |i| keys[i].clone());
    let anchor_idx = 12usize;
    let anchor_key = keys[anchor_idx].clone();
    let intra_offset = 10.0_f32;
    let initial_offset = cache.start_offset(anchor_idx) + intra_offset;

    let mut ctrl = LazyListController::new("mixed-feed");
    ctrl.set_offset(initial_offset);
    let bounds = Constraints {
        max_width: 320.,
        max_height: 160.,
    };
    let mut scene = TestScene::new(bounds);

    let render_feed = |scene: &mut TestScene,
                       ctrl: &mut LazyListController,
                       keys: &[String],
                       cache: &ExtentCache| {
        let snap = scene.render(
            lazy_column(320., 160., keys.len(), 40.)
                .spacing(4.)
                .overscan(1)
                .extent_cache(cache.clone())
                .scroll_id("mixed-feed")
                .items_keyed(
                    ctrl,
                    |i| keys[i].clone(),
                    |k| keys.iter().position(|x| x == k),
                    |i| {
                        let h = height_for(&keys[i]);
                        button(keys[i].clone())
                            .size(300., h)
                            .on_click_id(keys[i].clone())
                    },
                ),
        );
        scene.host.sync_lazy_controller(ctrl);
        snap
    };

    render_feed(&mut scene, &mut ctrl, &keys, &cache);
    let before_id = scene
        .host
        .hit_targets
        .targets()
        .iter()
        .find(|t| t.action.as_deref() == Some(&anchor_key))
        .map(|t| t.id)
        .unwrap_or(0);

    // Repeated unchanged frame does zero layout and zero paint work.
    let repeat = render_feed(&mut scene, &mut ctrl, &keys, &cache);
    assert_eq!(repeat.profile.layouts_recomputed, 0);
    assert_eq!(repeat.profile.nodes_repainted, 0);
    assert!(!repeat.reconcile.remounted);

    // Prepend 5 mixed-height rows above the viewport.
    let mut prepended: Vec<String> = (0..5).map(|i| format!("pre-{i}")).collect();
    prepended.append(&mut keys);
    keys = prepended;

    let mut next_cache = ExtentCache::new(40.0, 4.0);
    for (i, key) in keys.iter().enumerate() {
        let h = if key.starts_with("pre-") {
            if i % 2 == 0 {
                56.0
            } else {
                28.0
            }
        } else {
            height_for(key)
        };
        next_cache.record_measured(key, None, h);
    }
    next_cache.ensure_prefix_offsets(keys.len(), |i| keys[i].clone());
    let expected_offset = next_cache.start_offset(anchor_idx + 5) + intra_offset;

    let after = render_feed(&mut scene, &mut ctrl, &keys, &next_cache);
    assert!(!after.reconcile.remounted);
    let after_target = scene
        .host
        .hit_targets
        .targets()
        .iter()
        .find(|t| t.action.as_deref() == Some(&anchor_key));
    if let Some(target) = after_target {
        assert_eq!(target.id, before_id);
    }
    assert!((scene.host.scroll_offset("mixed-feed").1 - expected_offset).abs() < 0.1);
}

#[test]
fn content_type_prevents_misattribution_and_forces_node_replacement_when_type_changes_for_same_key()
{
    let mut ctrl = LazyListController::new("mixed_types");
    let bounds = Constraints {
        max_width: 320.,
        max_height: 160.,
    };
    let mut scene = TestScene::new(bounds);

    let render_type =
        |scene: &mut TestScene, ctrl: &mut LazyListController, item_type: &'static str| {
            scene.render(lazy_column(320., 160., 1, 40.).items_keyed_typed(
                ctrl,
                |_| "shared-key".to_string(),
                |_| Some(0),
                |_| Some(item_type.to_string()),
                move |_, ct| {
                    if ct == Some("header") {
                        button("Header Item")
                            .size(300., 60.)
                            .on_click_id("header-action")
                    } else {
                        button("Normal Item")
                            .size(300., 40.)
                            .on_click_id("normal-action")
                    }
                },
            ))
        };

    // Render 1: header type
    let _first = render_type(&mut scene, &mut ctrl, "header");
    let first_id = scene
        .host
        .hit_targets
        .target_by_action("header-action")
        .unwrap()
        .id;

    // Render 2: identical key and type does zero layout/paint work and reuses ID
    let second = render_type(&mut scene, &mut ctrl, "header");
    assert_eq!(second.profile.layouts_recomputed, 0);
    assert_eq!(second.profile.nodes_repainted, 0);
    let second_id = scene
        .host
        .hit_targets
        .target_by_action("header-action")
        .unwrap()
        .id;
    assert_eq!(first_id, second_id);

    // Render 3: same key "shared-key" but content_type changes to "normal"
    let _third = render_type(&mut scene, &mut ctrl, "normal");
    let third_target = scene
        .host
        .hit_targets
        .target_by_action("normal-action")
        .unwrap();
    assert_ne!(
        third_target.id, first_id,
        "node ID must be replaced when content_type differs"
    );

    // Verify extent_cache namespacing by content_type
    let mut cache = ExtentCache::new(30.0, 0.0);
    cache.record_measured("shared-key", Some("header"), 60.0);
    cache.record_measured("shared-key", Some("normal"), 40.0);

    let mut header_cache = cache.clone();
    header_cache.ensure_prefix_offsets_typed(
        1,
        |_| "shared-key".to_string(),
        |_| Some("header".to_string()),
    );
    assert_eq!(header_cache.start_offset(0), 0.0);
    assert_eq!(header_cache.content_extent(1), 60.0);

    let mut normal_cache = cache.clone();
    normal_cache.ensure_prefix_offsets_typed(
        1,
        |_| "shared-key".to_string(),
        |_| Some("normal".to_string()),
    );
    assert_eq!(normal_cache.content_extent(1), 40.0);
}
