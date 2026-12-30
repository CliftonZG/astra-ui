use super::*;

fn down(x: f32, y: f32) -> PointerEvent {
    PointerEvent::Down {
        x,
        y,
        button: PointerButton::Primary,
    }
}

fn up(x: f32, y: f32) -> PointerEvent {
    PointerEvent::Up {
        x,
        y,
        button: PointerButton::Primary,
    }
}

#[test]
fn tap_and_double_tap_within_timeout_and_slop() {
    let mut r = GestureRecognizer::new();
    assert!(r.handle_pointer(&down(10.0, 20.0), 100).is_empty());
    assert_eq!(
        r.handle_pointer(&up(12.0, 21.0), 140),
        vec![GestureEvent::Tap { x: 12.0, y: 21.0 }]
    );

    assert!(r.handle_pointer(&down(14.0, 22.0), 260).is_empty());
    assert_eq!(
        r.handle_pointer(&up(14.0, 22.0), 300),
        vec![GestureEvent::DoubleTap { x: 14.0, y: 22.0 }]
    );
    // Next tap after a double-tap starts a fresh tap sequence.
    assert!(r.handle_pointer(&down(14.0, 22.0), 400).is_empty());
    assert_eq!(
        r.handle_pointer(&up(14.0, 22.0), 420),
        vec![GestureEvent::Tap { x: 14.0, y: 22.0 }]
    );
}

#[test]
fn double_tap_expires_after_timeout_or_distance() {
    let mut r = GestureRecognizer::new();
    r.handle_pointer(&down(0.0, 0.0), 0);
    assert_eq!(
        r.handle_pointer(&up(0.0, 0.0), 50),
        vec![GestureEvent::Tap { x: 0.0, y: 0.0 }]
    );
    r.handle_pointer(&down(0.0, 0.0), 400);
    assert_eq!(
        r.handle_pointer(&up(0.0, 0.0), 420),
        vec![GestureEvent::Tap { x: 0.0, y: 0.0 }]
    );
    r.handle_pointer(&down(100.0, 0.0), 500);
    assert_eq!(
        r.handle_pointer(&up(100.0, 0.0), 520),
        vec![GestureEvent::Tap { x: 100.0, y: 0.0 }]
    );
}

#[test]
fn long_press_emits_once_and_suppresses_tap() {
    let mut r = GestureRecognizer::new();
    r.handle_pointer(&down(50.0, 60.0), 100);
    assert!(r.poll_timeout(599).is_empty());
    assert_eq!(
        r.poll_timeout(600),
        vec![GestureEvent::LongPress { x: 50.0, y: 60.0 }]
    );
    assert!(r.poll_timeout(900).is_empty());
    assert!(r.handle_pointer(&up(50.0, 60.0), 950).is_empty());
}

#[test]
fn drag_respects_slop_and_computes_velocity() {
    let mut r = GestureRecognizer::new();
    r.handle_pointer(&down(0.0, 0.0), 0);
    assert!(r
        .handle_pointer(&PointerEvent::Move { x: 3.0, y: 4.0 }, 50)
        .is_empty());
    let evs = r.handle_pointer(&PointerEvent::Move { x: 10.0, y: 0.0 }, 100);
    assert_eq!(
        evs,
        vec![
            GestureEvent::DragStart { x: 0.0, y: 0.0 },
            GestureEvent::DragUpdate {
                x: 10.0,
                y: 0.0,
                delta_x: 10.0,
                delta_y: 0.0,
                velocity_x: 100.0,
                velocity_y: 0.0,
            },
        ]
    );
    assert_eq!(
        r.handle_pointer(&up(20.0, 0.0), 200),
        vec![GestureEvent::DragEnd {
            x: 20.0,
            y: 0.0,
            velocity_x: 100.0,
            velocity_y: 0.0
        }]
    );
}

#[test]
fn swipe_emits_for_fast_long_drag() {
    let mut r = GestureRecognizer::new();
    r.handle_pointer(&down(0.0, 0.0), 0);
    r.handle_pointer(&PointerEvent::Move { x: 100.0, y: 5.0 }, 100);
    let end = r.handle_pointer(&up(120.0, 5.0), 120);
    assert_eq!(end.len(), 2);
    assert!(matches!(end[0], GestureEvent::DragEnd { .. }));
    assert_eq!(
        end[1],
        GestureEvent::Swipe {
            direction: SwipeDirection::Right,
            velocity_x: 1000.0,
            velocity_y: 0.0
        }
    );
}

#[test]
fn pinch_zoom_accumulates_scale_and_ignores_invalid_values() {
    let mut r = GestureRecognizer::new();
    assert_eq!(
        r.handle_pointer(&PointerEvent::Pinch { magnification: 1.5 }, 0),
        vec![GestureEvent::PinchZoom {
            magnification: 1.5,
            scale: 1.5
        }]
    );
    assert_eq!(
        r.handle_pointer(
            &PointerEvent::Pinch {
                magnification: f32::NAN
            },
            10
        ),
        vec![GestureEvent::PinchZoom {
            magnification: 1.0,
            scale: 1.5
        }]
    );
    assert!((r.pinch_scale() - 1.5).abs() < 1e-6);
}

#[test]
fn secondary_button_is_ignored() {
    let mut r = GestureRecognizer::new();
    assert!(r
        .handle_pointer(
            &PointerEvent::Down {
                x: 1.0,
                y: 2.0,
                button: PointerButton::Secondary
            },
            0
        )
        .is_empty());
    assert!(r
        .handle_pointer(
            &PointerEvent::Up {
                x: 1.0,
                y: 2.0,
                button: PointerButton::Secondary
            },
            50
        )
        .is_empty());
}
