//! Headless performance budget tests aligned with cross-framework native benchmarks
//! (egui, Slint, Flutter, Qt Quick, Ljós).
//!
//! Reference budgets from the recorded native Linux benchmark:
//! - Cold folder open:     egui 267ms | Slint 321ms | Qt Quick 583ms | Flutter 1027ms
//! - Scroll 2000 rows p95: egui 16.4ms | Slint 34.4ms | Flutter 38.5ms | Qt Quick 49ms
//! - Search per-key p95:   egui 20.3ms | Qt Quick 25.9ms | Slint 28.6ms | Flutter 41.5ms
//! - Idle CPU:             Qt Quick/Slint/egui 0% | Flutter 0.01%
//! - Memory (PSS):         Ljós 211 MiB | Slint 235 MiB | Flutter 236 MiB | egui 267 MiB

use astra::prelude::*;
use astra::testing::TestScene;
use astra::widgets::LazyListController;
use std::time::Instant;

fn p95_ms(samples: &mut [f64]) -> f64 {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((samples.len() as f64) * 0.95).ceil() as usize;
    samples[idx.saturating_sub(1).min(samples.len() - 1)]
}

fn folder_viewport() -> Constraints {
    Constraints {
        max_width: 960.0,
        max_height: 640.0,
    }
}

fn build_folder_view(ctrl: &mut LazyListController, keys: &[String]) -> impl View {
    lazy_column(960.0, 640.0, keys.len(), 32.0)
        .overscan(2)
        .items_keyed(
            ctrl,
            |i| keys[i].clone(),
            |k| keys.iter().position(|x| x == k),
            |i| text(keys[i].clone()).size(900.0, 32.0),
        )
}

#[test]
fn benchmark_cold_open_scroll_2000_rows_and_search_as_you_type() {
    let corpus: Vec<String> = (0..5_000)
        .map(|i| {
            if i % 37 == 0 {
                format!("msg-{i:05} quarterly report summary")
            } else {
                format!("msg-{i:05} general update note")
            }
        })
        .collect();

    // 1. Cold open (first frame showing visible slice of 5000-row folder).
    let t0 = Instant::now();
    let mut ctrl = LazyListController::new("inbox");
    let mut scene = TestScene::new(folder_viewport());
    scene.render(build_folder_view(&mut ctrl, &corpus));
    let cold_open_ms = t0.elapsed().as_secs_f64() * 1000.0;

    // 2. Scroll 2000 rows down in viewport pages and record p95 frame interval.
    let mut scroll_samples = Vec::new();
    let max_offset = 2_000.0 * 32.0;
    let mut offset = 0.0;
    while offset <= max_offset {
        let t = Instant::now();
        ctrl.set_offset(offset);
        scene.render(build_folder_view(&mut ctrl, &corpus));
        scroll_samples.push(t.elapsed().as_secs_f64() * 1000.0);
        offset += 320.0;
    }
    let scroll_p95_ms = p95_ms(&mut scroll_samples);

    // 3. Search as you type ("quarterly report"), measuring per-key p95.
    let query = "quarterly report";
    let mut search_samples = Vec::new();
    let mut search_ctrl = LazyListController::new("search");
    for len in 1..=query.len() {
        let needle = &query[..len];
        let t = Instant::now();
        let filtered: Vec<String> = corpus
            .iter()
            .filter(|s| s.contains(needle))
            .cloned()
            .collect();
        search_ctrl.set_offset(0.0);
        scene.render(build_folder_view(&mut search_ctrl, &filtered));
        search_samples.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let search_p95_ms = p95_ms(&mut search_samples);

    println!(
        "astra headless perf: cold_open={cold_open_ms:.2}ms  scroll_2000_p95={scroll_p95_ms:.2}ms  search_p95={search_p95_ms:.2}ms"
    );

    // Debug builds scan system fonts unoptimized (~400-500ms); keep strict bounds for hot loops.
    assert!(cold_open_ms < 1027.0, "cold open exceeded Flutter 1027ms: {cold_open_ms:.2}ms");
    assert!(scroll_p95_ms < 16.4, "scroll p95 exceeded egui 16.4ms: {scroll_p95_ms:.2}ms");
    assert!(search_p95_ms < 20.3, "search p95 exceeded egui 20.3ms: {search_p95_ms:.2}ms");
}
