use super::scroll_2d::*;

#[test]
fn clamps_2d_scroll_and_computes_thumb_metrics() {
    let mut s = ScrollState2D::new();
    s.scroll_by(5000.0, -50.0, (400.0, 300.0), (1000.0, 900.0));
    assert_eq!(s.offset_x, 600.0);
    assert_eq!(s.offset_y, 0.0);
    let tx = s.thumb_metrics_x(400.0, 1000.0, 200.0, 20.0);
    assert!(tx.visible && (tx.offset + tx.length - 200.0).abs() < 1e-4);
    let hidden = s.thumb_metrics_y(500.0, 400.0, 200.0, 20.0);
    assert!(!hidden.visible);
}

#[test]
fn thumb_drag_maps_cleanly_and_momentum_settles() {
    let mid = ScrollState2D::offset_from_thumb_drag(110.0, 10.0, 200.0, 40.0, 200.0, 1000.0);
    assert!((mid - 400.0).abs() < 1e-3);

    let mut s = ScrollState2D::new();
    s.fling(0.0, 600.0);
    let mut steps = 0;
    while s.tick_momentum(1.0 / 60.0, (400.0, 300.0), (400.0, 2000.0)) {
        steps += 1;
        assert!(steps < 200, "momentum failed to settle");
    }
    assert!(s.offset_y > 50.0);
    assert_eq!(s.velocity_y, 0.0);
}

#[test]
fn axis_lock_prevents_slow_diagonal_snap_back() {
    let mut s = ScrollState2D::new();
    let vp = (300.0, 200.0);
    let content = (1200.0, 200.0);
    s.begin_gesture();
    // Initial gesture moves predominantly vertically -> locks Vertical.
    let d1 = s.scroll_axis_locked(-1.0, 6.0, ScrollAxis::Horizontal, vp, content);
    assert_eq!(d1, 6.0);
    assert_eq!(s.locked_axis(), Some(ScrollAxis::Vertical));
    // Subsequent slight horizontal jitter must NOT flip back to dx=-4.0.
    let d2 = s.scroll_axis_locked(-4.0, 2.0, ScrollAxis::Horizontal, vp, content);
    assert_eq!(d2, 2.0);
    assert_eq!(s.offset_x, 8.0);
    // Ending the gesture unlocks for the next flick.
    s.end_gesture();
    assert_eq!(s.locked_axis(), None);
    let d3 = s.scroll_axis_locked(10.0, -1.0, ScrollAxis::Horizontal, vp, content);
    assert_eq!(d3, 10.0);
    assert_eq!(s.locked_axis(), Some(ScrollAxis::Horizontal));
}

#[test]
fn scroll_2d_axis_locked_separates_horizontal_and_vertical_gestures() {
    let mut s = ScrollState2D::new();
    let vp = (300.0, 200.0);
    let content = (1000.0, 900.0);
    s.begin_gesture();
    assert_eq!(s.scroll_2d_axis_locked(24.0, 3.0, vp, content), (24.0, 0.0));
    assert_eq!(s.locked_axis(), Some(ScrollAxis::Horizontal));
    assert_eq!(
        s.scroll_2d_axis_locked(12.0, 40.0, vp, content),
        (12.0, 0.0)
    );
    assert_eq!((s.offset_x, s.offset_y), (36.0, 0.0));
    s.end_gesture();
    assert_eq!(s.scroll_2d_axis_locked(4.0, 30.0, vp, content), (0.0, 30.0));
    assert_eq!(s.locked_axis(), Some(ScrollAxis::Vertical));
    assert_eq!((s.offset_x, s.offset_y), (36.0, 30.0));
}

#[test]
fn bouncing_physics_applies_resistance_and_springs_back_to_zero() {
    let mut s = ScrollState2D::new().with_physics(ScrollPhysics::Bouncing);
    let vp = (400.0, 300.0);
    let content = (400.0, 900.0);

    // Pull past top edge: clamped offset stays 0, overscroll goes negative with damping.
    s.scroll_by(0.0, -100.0, vp, content);
    assert_eq!(s.offset_y, 0.0);
    let first_pull = s.overscroll_y;
    assert!(first_pull < 0.0 && first_pull > -100.0);
    assert!((s.visual_offset().1 - first_pull).abs() < 1e-4);

    // Second equal pull adds strictly less displacement (diminishing rubber-band resistance).
    s.scroll_by(0.0, -100.0, vp, content);
    let second_delta = s.overscroll_y - first_pull;
    assert!(second_delta < 0.0 && second_delta.abs() < first_pull.abs());

    // Spring-back settles cleanly to 0.0 so idle wakeups stop.
    let mut steps = 0;
    while s.tick_momentum(1.0 / 60.0, vp, content) {
        steps += 1;
        assert!(steps < 360, "bouncing overscroll failed to settle");
    }
    assert_eq!(s.overscroll_y, 0.0);
    assert_eq!(s.offset_y, 0.0);

    // Pull past bottom edge: clamped offset stays at max (600), overscroll goes positive.
    s.scroll_by(0.0, 800.0, vp, content);
    assert_eq!(s.offset_y, 600.0);
    assert!(s.overscroll_y > 0.0);
    // Pulling back toward 0 consumes overscroll 1:1 before moving offset_y.
    let before = s.overscroll_y;
    s.scroll_by(0.0, -10.0, vp, content);
    assert!((s.overscroll_y - (before - 10.0)).abs() < 1e-4);
    assert_eq!(s.offset_y, 600.0);
}

#[test]
fn wheel_gesture_suppresses_appkit_momentum_tail_and_tick_bounce_preserves_offset() {
    let mut s = ScrollState2D::new().with_physics(ScrollPhysics::Bouncing);
    let vp = (400.0, 300.0);
    let content = (400.0, 900.0);

    assert!(s.begin_wheel_gesture(1.0));
    s.scroll_by(0.0, 700.0, vp, content);
    assert_eq!(s.offset_y, 600.0);
    assert!(s.overscroll_y > 0.0);

    // Ending while overscrolled signals spring wakeup & starts ignoring momentum tail.
    assert!(s.end_wheel_gesture(1.2));
    assert!(s.is_ignoring_momentum_tail());

    // Fake TouchPhase::Started arriving 50ms later (AppKit momentumPhase::Began) is suppressed.
    assert!(!s.begin_wheel_gesture(1.25));
    assert!(s.is_ignoring_momentum_tail());

    // Real new gesture after 220ms is accepted.
    assert!(s.begin_wheel_gesture(1.50));
    assert!(!s.is_ignoring_momentum_tail());

    // `tick_bounce` settles overscroll without ever re-clamping `offset_y`.
    s.end_wheel_gesture(1.6);
    let mut steps = 0;
    while s.tick_bounce(1.0 / 60.0) {
        steps += 1;
        assert!(steps < 360, "tick_bounce failed to settle");
    }
    assert_eq!(s.overscroll_y, 0.0);
    assert_eq!(s.offset_y, 600.0);
}

#[test]
fn release_if_idle_recovers_from_delayed_touch_ended() {
    let mut s = ScrollState2D::new().with_physics(ScrollPhysics::Bouncing);
    let vp = (400.0, 300.0);
    let content = (400.0, 900.0);

    // Live finger drag: never auto-releases even when held idle past `idle_secs`.
    assert!(s.begin_wheel_gesture(1.0));
    assert!(!s.is_in_momentum_phase());
    s.scroll_by(0.0, 700.0, vp, content);
    s.mark_activity(1.02);
    assert!(!s.release_if_idle(2.0, 0.06));
    assert!(s.is_gesture_active());

    // Reset to normal end (no overscroll), then AppKit momentum start 20ms later.
    let mut m = ScrollState2D::new().with_physics(ScrollPhysics::Bouncing);
    assert!(m.begin_wheel_gesture(1.0));
    assert!(!m.end_wheel_gesture(1.10));
    assert!(m.begin_wheel_gesture(1.12));
    assert!(m.is_in_momentum_phase());
    m.scroll_by(0.0, 700.0, vp, content);
    m.mark_activity(1.14);
    assert!(!m.release_if_idle(1.16, 0.06));
    assert!(m.release_if_idle(1.22, 0.06));
    assert!(!m.is_gesture_active());
    assert!(m.is_ignoring_momentum_tail());
}
