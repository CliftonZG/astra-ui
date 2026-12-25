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
    list.pad(8.0)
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

    // Hover / pointer move sweep across viewport.
    let mut hover = Vec::with_capacity(40);
    for step in 0..40 {
        let y = 16.0 + ((step * 17) % 720) as f32;
        let t = Instant::now();
        let _ = scene.dispatch(UiEvent::PointerMove { x: 200.0, y });
        hover.push(t.elapsed().as_secs_f64() * 1000.0);
    }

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
        "| {n:>5} rows ({:>4} sem, {:>4} cmds) | {mount_ms:>7.2} | {:>6.3} / {:>6.3} | {:>6.3} / {:>6.3} | {:>6.2} / {:>6.2} | {:>6.2} / {:>6.2} |",
        initial.semantics.len(),
        initial.display_list.commands.len(),
        percentile_ms(&mut idle, 0.50),
        percentile_ms(&mut idle, 0.95),
        percentile_ms(&mut hover, 0.50),
        percentile_ms(&mut hover, 0.95),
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

    let mut hover = Vec::with_capacity(40);
    for step in 0..40 {
        let y = 16.0 + ((step * 17) % 720) as f32;
        let t = Instant::now();
        let _ = scene.dispatch(UiEvent::PointerMove { x: 200.0, y });
        hover.push(t.elapsed().as_secs_f64() * 1000.0);
    }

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
        "| 1M lazy ({:>4} sem, {:>4} cmds)   | {mount_ms:>7.2} | {:>6.3} / {:>6.3} | {:>6.3} / {:>6.3} | {:>6.2} / {:>6.2} | {:>6.2} / {:>6.2} |",
        initial.semantics.len(),
        initial.display_list.commands.len(),
        percentile_ms(&mut idle, 0.50),
        percentile_ms(&mut idle, 0.95),
        percentile_ms(&mut hover, 0.50),
        percentile_ms(&mut hover, 0.95),
        percentile_ms(&mut filter, 0.50),
        percentile_ms(&mut filter, 0.95),
        percentile_ms(&mut resize, 0.50),
        percentile_ms(&mut resize, 0.95),
    );
}

fn main() {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    println!("Astra UI headless gui-bench ({profile} build)");
    println!("All timings in ms (p50 / p95):");
    println!(
        "| Scenario                        | Mount   | Idle (p50/p95)  | Hover (p50/p95) | Filter (p50/p95) | Resize (p50/p95) |"
    );
    println!(
        "|---------------------------------|---------|-----------------|-----------------|------------------|------------------|"
    );
    for n in [250, 1_000, 2_500] {
        bench_scenario(n);
    }
    bench_lazy_million();
}
