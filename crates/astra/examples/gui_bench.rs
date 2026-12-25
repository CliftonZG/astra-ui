//! Repeatable headless `gui-bench`-style benchmark measuring mount, idle refresh,
//! hover/click, search filter, and resize latency (p50 / p95 / max) across element counts.
//!
//! Run in release:
//! `cargo run -p astra --example gui_bench --release`
//! Run in debug (everyday DX check):
//! `cargo run -p astra --example gui_bench`

use astra::prelude::*;
use astra::testing::TestScene;
use std::time::Instant;

fn percentile_ms(samples: &mut [f64], p: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.sort_by(|a, b| a.total_cmp(b));
    let idx = (((samples.len() - 1) as f64) * p).round() as usize;
    samples[idx.min(samples.len() - 1)]
}

const BUDGET_144HZ_MS: f64 = 1000.0 / 144.0;

fn miss_pct(samples: &[f64], budget_ms: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let missed = samples.iter().filter(|&&ms| ms > budget_ms).count();
    (missed as f64 / samples.len() as f64) * 100.0
}

fn measure_scroll(
    scene: &mut TestScene,
    bounds: Constraints,
    steps: usize,
    dy: f32,
) -> Vec<f64> {
    use astra::widgets::ScrollPhase;
    let mut out = Vec::with_capacity(steps);
    for i in 0..steps {
        let phase = if i == 0 {
            ScrollPhase::Started
        } else if i + 1 == steps {
            ScrollPhase::Ended
        } else {
            ScrollPhase::Moved
        };
        let t = Instant::now();
        let outcome = scene.dispatch(UiEvent::Scroll {
            x: 320.0,
            y: 320.0,
            dx: 0.0,
            dy,
            phase,
        });
        if outcome.needs_redraw {
            let _ = scene.host.refresh(bounds);
        }
        out.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    out
}

fn build_rows(count: usize, query: &str) -> impl View {
    let mut list = vstack(2.0);
    for i in 0..count {
        let label = format!("Row {i:05} — alpha beta gamma");
        if !query.is_empty() && !label.contains(query) {
            continue;
        }
        list = list.push(
            hstack(8.0)
                .push(text(label).ellipsis())
                .push(spacer())
                .push(button("Open").on_click_id(format!("open_{i}"))),
        );
    }
    let content_h = (count as f32) * 36.0;
    scroll_view(1280.0, 800.0, content_h)
        .push(list.pad(8.0))
        .scroll_id("bench_rows")
}

fn bench_scenario(n: usize) {
    let bounds = Constraints {
        max_width: 1280.0,
        max_height: 800.0,
    };
    let mut scene = TestScene::new(bounds);

    let t0 = Instant::now();
    let initial = scene.render(build_rows(n, ""));
    let mount_ms = t0.elapsed().as_secs_f64() * 1000.0;

    // Clean idle refresh (no state changes).
    let mut idle = Vec::with_capacity(20);
    for _ in 0..20 {
        let t = Instant::now();
        let _ = scene.host.refresh(bounds);
        idle.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    // Hover / pointer move sweep across viewport (including redraw when hover changes).
    // Hover sweep directly across the right-aligned `Open` buttons so every step triggers
    // a real hover-state change and redraw.
    let btn_x = initial
        .hit_targets
        .iter()
        .find(|t| t.action.as_deref().is_some_and(|a| a.starts_with("open_")))
        .map_or(1220.0, |t| t.rect.x + t.rect.width * 0.5);
    let mut hover = Vec::with_capacity(40);
    for step in 0..40 {
        let y = 16.0 + ((step * 17) % 720) as f32;
        let t = Instant::now();
        let outcome = scene.dispatch(UiEvent::PointerMove { x: btn_x, y });
        if outcome.needs_redraw {
            let _ = scene.host.refresh(bounds);
        }
        hover.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    // Scroll glide (small steady deltas) and fling (large rapid deltas).
    let mut glide = measure_scroll(&mut scene, bounds, 40, 12.0);
    let mut fling = measure_scroll(&mut scene, bounds, 24, 180.0);
    let glide_miss = miss_pct(&glide, BUDGET_144HZ_MS);
    let fling_miss = miss_pct(&fling, BUDGET_144HZ_MS);

    // Search filter toggle (full list <-> filtered subset).
    let mut filter = Vec::with_capacity(12);
    for step in 0..12 {
        let q = if step % 2 == 0 { "00" } else { "" };
        let t = Instant::now();
        let _ = scene.render(build_rows(n, q));
        filter.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    // Window resize sweep.
    let sizes = [
        (960.0, 640.0),
        (1600.0, 900.0),
        (1280.0, 800.0),
        (1024.0, 768.0),
    ];
    let mut resize = Vec::with_capacity(16);
    for step in 0..16 {
        let (w, h) = sizes[step % sizes.len()];
        let t = Instant::now();
        let _ = scene.resize(Constraints {
            max_width: w,
            max_height: h,
        });
        resize.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    println!(
        "| {n:>5} rows ({:>5} sem, {:>3} cmds) | {mount_ms:>6.2} | {:>5.3}/{:>5.3} | {:>5.3}/{:>5.3} | {:>5.2}/{:>5.2} ({:>4.0}%) | {:>5.2}/{:>5.2} ({:>4.0}%) | {:>5.2}/{:>5.2} | {:>5.2}/{:>5.2} |",
        initial.semantics.len(),
        initial.display_list.commands.len(),
        percentile_ms(&mut idle, 0.50),
        percentile_ms(&mut idle, 0.95),
        percentile_ms(&mut hover, 0.50),
        percentile_ms(&mut hover, 0.95),
        percentile_ms(&mut glide, 0.50),
        percentile_ms(&mut glide, 0.95),
        glide_miss,
        percentile_ms(&mut fling, 0.50),
        percentile_ms(&mut fling, 0.95),
        fling_miss,
        percentile_ms(&mut filter, 0.50),
        percentile_ms(&mut filter, 0.95),
        percentile_ms(&mut resize, 0.50),
        percentile_ms(&mut resize, 0.95),
    );
}

fn bench_lazy_million() {
    use astra::widgets::LazyListController;
    const TOTAL: usize = 1_000_000;
    const ROW_H: f32 = 32.0;
    let bounds = Constraints {
        max_width: 1280.0,
        max_height: 800.0,
    };
    let mut scene = TestScene::new(bounds);
    let mut ctrl = LazyListController::new("bench_feed");
    ctrl.set_offset(500_000.0 * ROW_H);

    let build = |ctrl: &mut LazyListController, vw: f32, vh: f32, q: &str| {
        let prefix = if q.is_empty() { "Row" } else { "Match" };
        lazy_column(vw, vh, TOTAL, ROW_H)
            .overscan(2)
            .items_keyed(
                ctrl,
                |i| format!("r-{i}"),
                |k| k.strip_prefix("r-")?.parse().ok(),
                move |i| {
                    hstack(8.0)
                        .push(text(format!("{prefix} {i:07} — alpha beta gamma")).ellipsis())
                        .push(spacer())
                        .push(button("Open").on_click_id(format!("open_{i}")))
                },
            )
    };

    let t0 = Instant::now();
    let initial = scene.render(build(&mut ctrl, 1280.0, 800.0, ""));
    let mount_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut idle = Vec::with_capacity(20);
    for _ in 0..20 {
        let t = Instant::now();
        let _ = scene.host.refresh(bounds);
        idle.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    // Hover sweep directly across the right-aligned `Open` buttons so every step triggers
    // a real hover-state change and redraw.
    let btn_x = initial
        .hit_targets
        .iter()
        .find(|t| t.action.as_deref().is_some_and(|a| a.starts_with("open_")))
        .map_or(1220.0, |t| t.rect.x + t.rect.width * 0.5);
    let mut hover = Vec::with_capacity(40);
    for step in 0..40 {
        let y = 16.0 + ((step * 17) % 720) as f32;
        let t = Instant::now();
        let outcome = scene.dispatch(UiEvent::PointerMove { x: btn_x, y });
        if outcome.needs_redraw {
            let _ = scene.host.refresh(bounds);
        }
        hover.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    // For LazyColumn, re-sync controller and rebuild visible window on each scroll step.
    let mut run_lazy_scroll = |steps: usize, dy: f32| {
        use astra::widgets::ScrollPhase;
        let mut out = Vec::with_capacity(steps);
        for i in 0..steps {
            let phase = if i == 0 {
                ScrollPhase::Started
            } else if i + 1 == steps {
                ScrollPhase::Ended
            } else {
                ScrollPhase::Moved
            };
            let t = Instant::now();
            let outcome = scene.dispatch(UiEvent::Scroll {
                x: 320.0,
                y: 320.0,
                dx: 0.0,
                dy,
                phase,
            });
            if outcome.needs_redraw {
                scene.host.sync_lazy_controller(&mut ctrl);
                let _ = scene.render(build(&mut ctrl, 1280.0, 800.0, ""));
            }
            out.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        out
    };
    let mut glide = run_lazy_scroll(40, 12.0);
    let mut fling = run_lazy_scroll(24, 180.0);
    let glide_miss = miss_pct(&glide, BUDGET_144HZ_MS);
    let fling_miss = miss_pct(&fling, BUDGET_144HZ_MS);

    let mut filter = Vec::with_capacity(12);
    for step in 0..12 {
        let q = if step % 2 == 0 { "00" } else { "" };
        let t = Instant::now();
        let _ = scene.render(build(&mut ctrl, 1280.0, 800.0, q));
        filter.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    let sizes = [
        (960.0, 640.0),
        (1600.0, 900.0),
        (1280.0, 800.0),
        (1024.0, 768.0),
    ];
    let mut resize = Vec::with_capacity(16);
    for step in 0..16 {
        let (w, h) = sizes[step % sizes.len()];
        let t = Instant::now();
        let _ = scene.render(build(&mut ctrl, w, h, ""));
        resize.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    println!(
        "| 1M lazy ({:>5} sem, {:>3} cmds)    | {mount_ms:>6.2} | {:>5.3}/{:>5.3} | {:>5.3}/{:>5.3} | {:>5.2}/{:>5.2} ({:>4.0}%) | {:>5.2}/{:>5.2} ({:>4.0}%) | {:>5.2}/{:>5.2} | {:>5.2}/{:>5.2} |",
        initial.semantics.len(),
        initial.display_list.commands.len(),
        percentile_ms(&mut idle, 0.50),
        percentile_ms(&mut idle, 0.95),
        percentile_ms(&mut hover, 0.50),
        percentile_ms(&mut hover, 0.95),
        percentile_ms(&mut glide, 0.50),
        percentile_ms(&mut glide, 0.95),
        glide_miss,
        percentile_ms(&mut fling, 0.50),
        percentile_ms(&mut fling, 0.95),
        fling_miss,
        percentile_ms(&mut filter, 0.50),
        percentile_ms(&mut filter, 0.95),
        percentile_ms(&mut resize, 0.50),
        percentile_ms(&mut resize, 0.95),
    );
}

fn build_dashboard(count: usize, desc: bool, compact: bool, pulse: f32) -> impl View {
    let header = hstack(12.0)
        .push(text_field("Search...").field_id("bench_search"))
        .push(switch("Compact", compact))
        .push(text("LIVE").opacity(pulse));
    let mut list = vstack(if compact { 1.0 } else { 2.0 });
    for k in 0..count {
        let i = if desc { count - 1 - k } else { k };
        list = list.push(
            hstack(8.0)
                .push(text(format!("Row {i:05} — alpha beta gamma")).ellipsis())
                .push(spacer())
                .push(button("Open").on_click_id(format!("open_{i}"))),
        );
    }
    vstack(6.0)
        .push(header.pad(8.0))
        .push(
            scroll_view(1280.0, 740.0, (count as f32) * 36.0)
                .push(list.pad(8.0))
                .scroll_id("dash_rows"),
        )
}

fn bench_interactions(n: usize) {
    use astra::text_input::TextInputEvent;
    let bounds = Constraints {
        max_width: 1280.0,
        max_height: 800.0,
    };
    let mut scene = TestScene::new(bounds);
    let initial = scene.render(build_dashboard(n, false, false, 1.0));

    // Focus the header text_field once, then alternate Insert('z') / Backspace + redraw.
    if let Some(tf) = initial
        .hit_targets
        .iter()
        .find(|t| t.focusable && t.rect.y < 60.0)
    {
        let _ = scene.dispatch(UiEvent::PointerDown {
            x: tf.rect.x + tf.rect.width * 0.5,
            y: tf.rect.y + tf.rect.height * 0.5,
        });
        let _ = scene.dispatch(UiEvent::PointerUp);
        let _ = scene.host.refresh(bounds);
    }
    let mut typing = Vec::with_capacity(30);
    for step in 0..30 {
        let ev = if step % 2 == 0 {
            TextInputEvent::Insert("z".to_owned())
        } else {
            TextInputEvent::Backspace
        };
        let t = Instant::now();
        let outcome = scene.dispatch(UiEvent::Text(ev));
        if outcome.needs_redraw {
            let _ = scene.host.refresh(bounds);
        }
        typing.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    // Toggle header Switch (same topology, 1 property changed).
    let mut toggle = Vec::with_capacity(20);
    for step in 0..20 {
        let t = Instant::now();
        let _ = scene.render(build_dashboard(n, false, step % 2 == 0, 1.0));
        toggle.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    // Sort (reverse all row labels in place, same topology).
    let mut sort = Vec::with_capacity(12);
    for step in 0..12 {
        let t = Instant::now();
        let _ = scene.render(build_dashboard(n, step % 2 == 0, false, 1.0));
        sort.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    // Motion (single header indicator opacity tick per frame).
    let mut motion = Vec::with_capacity(30);
    for step in 0..30 {
        let pulse = 0.25 + 0.75 * ((step as f32 * 0.2).sin() * 0.5 + 0.5);
        let t = Instant::now();
        let _ = scene.render(build_dashboard(n, false, false, pulse));
        motion.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let motion_miss = miss_pct(&motion, BUDGET_144HZ_MS);

    println!(
        "| {n:>5} rows ({:>5} sem) | {:>5.3}/{:>5.3} | {:>5.2}/{:>5.2} | {:>5.2}/{:>5.2} | {:>5.2}/{:>5.2} ({:>4.0}%) |",
        initial.semantics.len(),
        percentile_ms(&mut typing, 0.50),
        percentile_ms(&mut typing, 0.95),
        percentile_ms(&mut toggle, 0.50),
        percentile_ms(&mut toggle, 0.95),
        percentile_ms(&mut sort, 0.50),
        percentile_ms(&mut sort, 0.95),
        percentile_ms(&mut motion, 0.50),
        percentile_ms(&mut motion, 0.95),
        motion_miss,
    );
}

fn main() {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    println!("Astra UI headless gui-bench ({profile} build, CPU-side only — excludes GPU fence)");
    println!("All timings in ms (p50/p95); miss% = frames > 6.94ms (144 Hz budget):");
    println!(
        "| Scenario                         | Mount  | Idle        | Hover       | Glide (miss%)       | Fling (miss%)       | Filter      | Resize      |"
    );
    println!(
        "|----------------------------------|--------|-------------|-------------|---------------------|---------------------|-------------|-------------|"
    );
    for n in [250, 1_000, 2_500] {
        bench_scenario(n);
    }
    bench_lazy_million();

    println!();
    println!("Interactions with header search/switch/motion above N eager rows (p50/p95 ms):");
    println!("| Scenario               | Type        | Toggle      | Sort        | Motion (miss%)      |");
    println!("|------------------------|-------------|-------------|-------------|---------------------|");
    for n in [250, 1_000, 2_500] {
        bench_interactions(n);
    }
}
