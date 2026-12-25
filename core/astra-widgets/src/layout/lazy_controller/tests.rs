use super::*;

#[test]
fn scroll_anchor_preserves_top_key_and_intra_offset_across_prepend() {
    let mut keys: Vec<String> = (0..100).map(|i| format!("row-{i}")).collect();
    let mut ctrl = LazyListController::new("items");
    let metrics = LazyMetrics::new(keys.len(), 32.0, 0.0, 240.0);
    ctrl.set_offset(330.0);
    assert!(ctrl.take_pending_offset().is_some());
    ctrl.reconcile_anchor(
        metrics,
        |i| keys[i].clone(),
        |k| keys.iter().position(|x| x == k),
    );
    assert_eq!(
        ctrl.anchor,
        Some(ScrollAnchor {
            key: "row-10".into(),
            intra_offset: 10.0,
        })
    );

    let mut prepended: Vec<String> = (0..25).map(|i| format!("new-{i}")).collect();
    prepended.append(&mut keys);
    keys = prepended;

    let next_metrics = LazyMetrics::new(keys.len(), 32.0, 0.0, 240.0);
    let adjusted = ctrl.reconcile_anchor(
        next_metrics,
        |i| keys[i].clone(),
        |k| keys.iter().position(|x| x == k),
    );
    assert!(adjusted);
    assert!((ctrl.offset() - (35.0 * 32.0 + 10.0)).abs() < 0.01);
    assert_eq!(
        ctrl.anchor,
        Some(ScrollAnchor {
            key: "row-10".into(),
            intra_offset: 10.0,
        })
    );
}

#[test]
fn plan_bounds_materialization_with_pinned_and_focused_rows() {
    let mut ctrl = LazyListController::new("huge");
    let metrics = LazyMetrics::new(100_000, 32.0, 0.0, 256.0);
    ctrl.set_offset(50_000.0 * 32.0);
    ctrl.pin_key("row-5");
    ctrl.focused_index = Some(99_999);
    let plan = ctrl.plan(metrics, 2, |k| k.strip_prefix("row-")?.parse().ok());
    assert!(plan.materialized_indices.contains(&5));
    assert!(plan.materialized_indices.contains(&50_000));
    assert!(plan.materialized_indices.contains(&99_999));
    assert!(plan.materialized_indices.len() <= 16);
}

#[test]
fn stick_to_bottom_follows_appends_disengages_on_scroll_up_and_reengages_at_tail() {
    let mut keys: Vec<String> = (0..20).map(|i| format!("msg-{i}")).collect();
    let mut ctrl = LazyListController::new("chat").with_stick_to_bottom(true);
    let m1 = LazyMetrics::new(keys.len(), 30.0, 0.0, 150.0);
    assert!(ctrl.is_following_bottom());
    assert!(ctrl.reconcile_anchor(m1, |i| keys[i].clone(), |k| keys.iter().position(|x| x == k)));
    assert!((ctrl.offset() - 450.0).abs() < 0.01);
    assert!(ctrl.take_pending_offset().is_some());

    // Appending new messages snaps cleanly to the new tail.
    for i in 20..25 {
        keys.push(format!("msg-{i}"));
    }
    let m2 = LazyMetrics::new(keys.len(), 30.0, 0.0, 150.0);
    assert!(ctrl.reconcile_anchor(m2, |i| keys[i].clone(), |k| keys.iter().position(|x| x == k)));
    assert!((ctrl.offset() - 600.0).abs() < 0.01);
    assert!(ctrl.take_pending_offset().is_some());

    // User scrolls up -> disengages auto-follow; subsequent appends must NOT yank viewport.
    ctrl.sync_external_offset_with_bounds(240.0, m2.max_scroll());
    assert!(!ctrl.is_following_bottom());
    keys.push("msg-25".into());
    let m3 = LazyMetrics::new(keys.len(), 30.0, 0.0, 150.0);
    ctrl.reconcile_anchor(m3, |i| keys[i].clone(), |k| keys.iter().position(|x| x == k));
    assert!((ctrl.offset() - 240.0).abs() < 0.01);

    // User scrolls back to bottom -> re-engages auto-follow.
    ctrl.sync_external_offset_with_bounds(m3.max_scroll(), m3.max_scroll());
    assert!(ctrl.is_following_bottom());
    keys.push("msg-26".into());
    let m4 = LazyMetrics::new(keys.len(), 30.0, 0.0, 150.0);
    assert!(ctrl.reconcile_anchor(m4, |i| keys[i].clone(), |k| keys.iter().position(|x| x == k)));
    assert!((ctrl.offset() - m4.max_scroll()).abs() < 0.01);
}
