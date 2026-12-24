//! Deterministic animation / time-stepping through the headless `TestScene`.
//!
//! The scene owns no clock (`AstraApp`/`DeclarativeHost` have no animation runtime), so each
//! test owns its `Animatable` / `TimerScheduler` and drives it through the `world` closure.
//! The drivers feed a fixed `dt`, re-render via the real layout/paint path, and hard-cap the
//! number of steps so a running animation can never hang the suite.

use astra::animation::{Animatable, SpringSpec};
use astra::prelude::*;
use astra::runtime::timers::{TimerMode, TimerScheduler};
use astra::testing::TestScene;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_nanos(16_666_667); // ~1/60 s

fn bounds() -> Constraints {
    Constraints {
        max_width: 240.,
        max_height: 80.,
    }
}

/// Render a single text node whose label mirrors a signal, then bind it so later
/// `advance*` passes patch the label in place as the signal changes.
fn mount_bound_label(scene: &mut TestScene, label: Rc<Cell<i32>>) {
    scene.render(text("0").on_click_id("value").size(120., 40.));
    let id = scene
        .host
        .hit_targets
        .target_by_action("value")
        .expect("value node")
        .id;
    scene
        .host
        .reactive_bindings
        .bind_label(id, move || label.get().to_string());
}

#[test]
fn spring_reaches_target_across_bounded_steps() {
    let mut scene = TestScene::new(bounds());
    let shown = Rc::new(Cell::new(0_i32));
    mount_bound_label(&mut scene, Rc::clone(&shown));

    let mut anim = Animatable::new(0.0_f32);
    anim.animate_to(100.0, SpringSpec::SMOOTH);

    let mut steps = 0u32;
    let shown_w = Rc::clone(&shown);
    let settled = scene.advance_until_idle(FRAME, Duration::from_secs(5), |dt| {
        let running = anim.tick(dt.as_secs_f32());
        shown_w.set(anim.get().round() as i32);
        steps += 1;
        running
    });

    assert!(settled, "spring settled within the 5 s cap");
    assert!(
        (anim.get() - 100.0).abs() <= SpringSpec::SMOOTH.visibility_threshold,
        "final value {} within threshold of target",
        anim.get()
    );
    assert!(
        steps > 1,
        "animation genuinely stepped ({steps} frames), did not snap"
    );
}

#[test]
fn bounded_drivers_return_true_when_settled_and_false_without_hanging() {
    let mut scene = TestScene::new(bounds());

    // Positive: a real spring settles and reports true.
    let mut anim = Animatable::new(0.0_f32);
    anim.animate_to(1.0, SpringSpec::SNAPPY);
    let settled = scene.advance_until_idle(FRAME, Duration::from_secs(5), |dt| {
        anim.tick(dt.as_secs_f32())
    });
    assert!(settled);

    // Negative: a world that never settles hits the time cap and returns false (no hang).
    let hit_cap = scene.advance_until_idle(FRAME, Duration::from_millis(100), |_dt| true);
    assert!(!hit_cap, "never-settling world must hit the cap, not hang");

    // Misuse: a zero step returns false immediately rather than looping forever.
    let zero_step = scene.advance_until_idle(Duration::ZERO, Duration::from_secs(1), |_dt| true);
    assert!(!zero_step, "zero step is rejected without looping");

    // advance_until mirrors the same bounded contract: true when the predicate holds.
    let hit = Rc::new(Cell::new(false));
    let hit_w = Rc::clone(&hit);
    let mut ticks = 0u32;
    let reached = scene.advance_until(
        FRAME,
        Duration::from_secs(5),
        |_frame| hit_w.get(),
        |_dt| {
            ticks += 1;
            if ticks >= 3 {
                hit_w.set(true);
            }
            true
        },
    );
    assert!(
        reached,
        "advance_until returns true once the predicate holds"
    );

    // Unsatisfiable predicate: the cap bounds it and it returns false without hanging.
    let never = scene.advance_until(FRAME, Duration::from_millis(50), |_frame| false, |_dt| true);
    assert!(!never, "unsatisfiable predicate must hit the cap, not hang");
}

#[test]
fn zero_work_after_settle() {
    let mut scene = TestScene::new(bounds());
    let shown = Rc::new(Cell::new(0_i32));
    mount_bound_label(&mut scene, Rc::clone(&shown));

    let mut anim = Animatable::new(0.0_f32);
    anim.animate_to(100.0, SpringSpec::SMOOTH);

    let shown_w = Rc::clone(&shown);
    let settled = scene.advance_until_idle(FRAME, Duration::from_secs(5), |dt| {
        let running = anim.tick(dt.as_secs_f32());
        shown_w.set(anim.get().round() as i32);
        running
    });
    assert!(settled);

    // One more step past settle: the idle world changes nothing, so the frame does no work.
    let shown_w2 = Rc::clone(&shown);
    let frame = scene.advance(FRAME, |dt| {
        let running = anim.tick(dt.as_secs_f32());
        shown_w2.set(anim.get().round() as i32);
        running
    });
    assert_eq!(frame.profile.nodes_repainted, 0, "no repaint once idle");
    assert_eq!(frame.profile.layouts_recomputed, 0, "no relayout once idle");
}

/// Drive a repeating timer against a virtual `Instant` base advanced by fixed steps,
/// flipping a caret-visibility bool. The sequence must be identical across two runs and
/// must never read the wall clock during stepping (only the captured base + accumulated dt).
fn run_caret_blink() -> Vec<bool> {
    let mut scene = TestScene::new(bounds());
    scene.render(text("caret").size(40., 40.));

    let base = Instant::now(); // captured once; never re-read while stepping
    let mut sched = TimerScheduler::new();
    let visible = Arc::new(Mutex::new(true));
    let flip = Arc::clone(&visible);
    sched.start(
        TimerMode::Repeated,
        Duration::from_millis(500),
        base,
        move || {
            let mut v = flip.lock().expect("caret lock");
            *v = !*v;
        },
    );

    let mut now = base;
    let mut samples = Vec::new();
    for _ in 0..8 {
        let step = Duration::from_millis(250);
        scene.advance(step, |dt| {
            now += dt;
            sched.poll_due(now) > 0
        });
        samples.push(*visible.lock().expect("caret lock"));
    }
    samples
}

#[test]
fn caret_timer_toggles_deterministically_across_runs() {
    let first = run_caret_blink();
    let second = run_caret_blink();
    assert_eq!(
        first, second,
        "virtual-clock timer stepping is reproducible"
    );

    // 500 ms timer, 250 ms steps: flips on every second step (steps 2, 4, 6, 8).
    let expected = vec![true, false, false, true, true, false, false, true];
    assert_eq!(first, expected);
}
