//! Headless performance tests for the virtualized folder view.
//!
//! The correctness invariant is machine-independent: rendering and scrolling a
//! 5000-row folder must only ever lay out and paint a bounded, viewport-sized
//! slice, never the whole corpus. That is what these tests assert, so they stay
//! deterministic across CI hardware.
//!
//! Wall-clock millisecond comparisons against other frameworks are reported by
//! the `report_cross_framework_timings` benchmark below. It is `#[ignore]`d
//! because absolute timings depend on the host machine and build profile; run it
//! on demand with `cargo test -p astra --test perf_budgets -- --ignored --nocapture`.
//!
//! Reference budgets from a recorded native Linux benchmark (release builds):
//! - Cold folder open:     egui 267ms | Slint 321ms | Qt Quick 583ms | Flutter 1027ms
//! - Scroll 2000 rows p95: egui 16.4ms | Slint 34.4ms | Flutter 38.5ms | Qt Quick 49ms
//! - Search per-key p95:   egui 20.3ms | Qt Quick 25.9ms | Slint 28.6ms | Flutter 41.5ms

use astra::prelude::*;
use astra::testing::TestScene;
use astra::widgets::LazyListController;
use std::time::Instant;

const CORPUS_ROWS: usize = 5_000;
const ROW_HEIGHT: f32 = 32.0;
const VIEWPORT_H: f32 = 640.0;
const OVERSCAN: usize = 2;

/// Rows a 640px viewport can show at 32px each, plus overscan on both edges.
/// Any bounded-work assertion compares against this, never against the corpus size.
fn max_live_rows() -> usize {
    (VIEWPORT_H / ROW_HEIGHT).ceil() as usize + 2 * OVERSCAN + 2
}

fn p95_ms(samples: &mut [f64]) -> f64 {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((samples.len() as f64) * 0.95).ceil() as usize;
    samples[idx.saturating_sub(1).min(samples.len() - 1)]
}

fn folder_viewport() -> Constraints {
    Constraints {
        max_width: 960.0,
        max_height: VIEWPORT_H,
    }
}

fn build_folder_view(ctrl: &mut LazyListController, keys: &[String]) -> impl View {
    lazy_column(960.0, VIEWPORT_H, keys.len(), ROW_HEIGHT)
        .overscan(OVERSCAN)
        .items_keyed(
            ctrl,
            |i| keys[i].clone(),
            |k| keys.iter().position(|x| x == k),
            |i| text(keys[i].clone()).size(900.0, ROW_HEIGHT),
        )
}

fn corpus() -> Vec<String> {
    (0..CORPUS_ROWS)
        .map(|i| {
            if i % 37 == 0 {
                format!("msg-{i:05} quarterly report summary")
            } else {
                format!("msg-{i:05} general update note")
            }
        })
        .collect()
}

/// Cold open and scrolling a 5000-row folder must only paint a viewport-sized
/// slice. This is the real virtualization guarantee and holds on any hardware.
#[test]
fn virtualized_folder_paints_only_a_bounded_slice() {
    let corpus = corpus();
    let cap = max_live_rows();

    let mut ctrl = LazyListController::new("inbox");
    let mut scene = TestScene::new(folder_viewport());

    // Cold open: first frame of a 5000-row folder paints only the visible window.
    let first = scene.render(build_folder_view(&mut ctrl, &corpus));
    assert!(
        first.profile.nodes_repainted <= cap,
        "cold open painted {} rows for a {}-row corpus; expected <= {} (viewport + overscan)",
        first.profile.nodes_repainted,
        CORPUS_ROWS,
        cap,
    );

    // Scroll two thousand rows down in viewport pages; each frame stays bounded.
    let max_offset = 2_000.0 * ROW_HEIGHT;
    let mut offset = 0.0;
    while offset <= max_offset {
        ctrl.set_offset(offset);
        let frame = scene.render(build_folder_view(&mut ctrl, &corpus));
        assert!(
            frame.profile.layouts_recomputed <= cap,
            "scroll frame at offset {offset} laid out {} rows; expected <= {cap}",
            frame.profile.layouts_recomputed,
        );
        assert!(
            frame.hit_targets.len() <= cap,
            "scroll frame at offset {offset} kept {} hit targets; expected <= {cap}",
            frame.hit_targets.len(),
        );
        offset += 320.0;
    }
}

/// Search-as-you-type must also window its results instead of painting every match.
#[test]
fn search_as_you_type_stays_windowed() {
    let corpus = corpus();
    let cap = max_live_rows();
    let query = "quarterly report";
    let mut search_ctrl = LazyListController::new("search");
    let mut scene = TestScene::new(folder_viewport());

    for len in 1..=query.len() {
        let needle = &query[..len];
        let filtered: Vec<String> = corpus
            .iter()
            .filter(|s| s.contains(needle))
            .cloned()
            .collect();
        search_ctrl.set_offset(0.0);
        let frame = scene.render(build_folder_view(&mut search_ctrl, &filtered));
        assert!(
            frame.profile.nodes_repainted <= cap,
            "search '{needle}' painted {} of {} matches; expected <= {cap}",
            frame.profile.nodes_repainted,
            filtered.len(),
        );
    }
}

/// Reports wall-clock timings next to recorded cross-framework budgets. Hardware
/// dependent, so it never asserts and is `#[ignore]`d from the default gate.
#[test]
#[ignore = "hardware-dependent timings; run with --ignored --nocapture to compare"]
fn report_cross_framework_timings() {
    let corpus = corpus();

    let t0 = Instant::now();
    let mut ctrl = LazyListController::new("inbox");
    let mut scene = TestScene::new(folder_viewport());
    scene.render(build_folder_view(&mut ctrl, &corpus));
    let cold_open_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut scroll_samples = Vec::new();
    let max_offset = 2_000.0 * ROW_HEIGHT;
    let mut offset = 0.0;
    while offset <= max_offset {
        let t = Instant::now();
        ctrl.set_offset(offset);
        scene.render(build_folder_view(&mut ctrl, &corpus));
        scroll_samples.push(t.elapsed().as_secs_f64() * 1000.0);
        offset += 320.0;
    }
    let scroll_p95_ms = p95_ms(&mut scroll_samples);

    let query = "quarterly report";
    let mut search_samples = Vec::new();
    let mut search_ctrl = LazyListController::new("search");
    for len in 1..=query.len() {
        let needle = &query[..len];
        let filtered: Vec<String> = corpus
            .iter()
            .filter(|s| s.contains(needle))
            .cloned()
            .collect();
        let t = Instant::now();
        search_ctrl.set_offset(0.0);
        scene.render(build_folder_view(&mut search_ctrl, &filtered));
        search_samples.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let search_p95_ms = p95_ms(&mut search_samples);

    println!(
        "astra headless perf: cold_open={cold_open_ms:.2}ms (ref: egui 267 / Flutter 1027)  \
         scroll_2000_p95={scroll_p95_ms:.2}ms (ref: egui 16.4 / Flutter 38.5)  \
         search_p95={search_p95_ms:.2}ms (ref: egui 20.3 / Flutter 41.5)"
    );
}
