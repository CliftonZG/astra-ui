use super::*;
use crate::col;
use crate::prelude::clear_canvas_painters;
use astra_render::DrawCommand;
use crate::{AstraApp, Constraints, StyleSheet};

#[test]
fn frametime_history_ring_buffer_wraps_and_preserves_order() {
    let mut hist: FrametimeHistory<4> = FrametimeHistory::new();
    assert!(hist.is_empty());
    assert_eq!(hist.capacity(), 4);
    assert_eq!(hist.latest_ms(), None);

    for ms in [10.0, 12.0, 14.0, 16.0, 18.0, 20.0] {
        hist.push_ms(ms);
    }
    assert_eq!(hist.len(), 4);
    assert_eq!(hist.latest_ms(), Some(20.0));
    let ordered: Vec<f32> = hist.iter_ordered().collect();
    assert_eq!(ordered, vec![14.0, 16.0, 18.0, 20.0]);
}

#[test]
fn frametime_history_computes_avg_fps_p99_and_p1_low() {
    let mut hist: FrametimeHistory<100> = FrametimeHistory::new();
    for _ in 0..99 {
        hist.push_ms(8.0);
    }
    hist.push_ms(25.0);

    // Mean frametime is (99 * 8 + 25) / 100 = 8.17 ms -> ~122.4 FPS.
    assert!((hist.avg_ms() - 8.17).abs() < 0.01);
    assert!((hist.avg_fps() - (1000.0 / 8.17)).abs() < 0.1);
    // Worst 1% frametime is 25.0 ms -> 40.0 FPS 1% low.
    assert!((hist.p99_ms() - 25.0).abs() < 0.001);
    assert!((hist.p1_low_fps() - 40.0).abs() < 0.01);
}

#[test]
fn frametime_history_ignores_invalid_samples_and_handles_empty() {
    let mut hist: FrametimeHistory<8> = FrametimeHistory::new();
    assert_eq!(hist.avg_fps(), 0.0);
    assert_eq!(hist.p99_ms(), 0.0);
    assert_eq!(hist.p1_low_fps(), 0.0);

    hist.push_ms(0.0);
    hist.push_ms(-5.0);
    hist.push_ms(f32::NAN);
    hist.push_ms(f32::INFINITY);
    assert!(hist.is_empty());

    hist.push_ms(16.0);
    assert_eq!(hist.len(), 1);
    assert!((hist.avg_fps() - 62.5).abs() < 0.01);

    hist.clear();
    assert!(hist.is_empty());
}

#[test]
fn fps_status_color_uses_semantic_thresholds() {
    let theme = ThemeTokens::dark();
    assert_eq!(fps_status_color(&theme, 120.0), theme.success());
    assert_eq!(fps_status_color(&theme, 60.0), theme.success());
    assert_eq!(fps_status_color(&theme, 45.0), theme.warning());
    assert_eq!(fps_status_color(&theme, 24.0), theme.danger());
    assert_eq!(fps_status_color(&theme, f32::NAN), theme.danger());
}

#[test]
fn sparkline_and_crosshair_emit_expected_display_commands() {
    clear_canvas_painters();
    let theme = ThemeTokens::dark();
    let mut hist = FrametimeHistory::<16>::new();
    for ms in [8.2, 8.4, 16.5, 9.1, 8.3] {
        hist.push_ms(ms);
    }

    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    let view = col![8.0;
        frametime_sparkline("hud-spark", 180.0, 52.0, &hist, theme.accent),
        crosshair_overlay("hud-xhair", 24.0, 4.0, 2.0, Color::WHITE),
    ];
    app.mount_and_render(
        view,
        Constraints {
            max_width: 400.0,
            max_height: 300.0,
        },
    );

    let dl = app.display_list();
    let hairlines = dl
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::Hairline { .. }))
        .count();
    let lines = dl
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::Line { .. }))
        .count();
    let fills = dl
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::FillRect { .. }))
        .count();

    assert!(hairlines >= 2, "expected 60fps & 120fps reference hairlines");
    assert_eq!(lines, 4, "expected 4 line segments for 5 samples");
    assert!(fills >= 4, "expected 4 crosshair arms");
    clear_canvas_painters();
}

#[test]
fn hud_composite_widgets_mount_and_render() {
    let theme = ThemeTokens::dark();
    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    let view = col![8.0;
        fps_hud_pill(&theme, 144.0, 118.0, 6.9),
        gaming_telemetry_bar(&theme, 144.0, 118.0, 4.2, 7.8, 6144.0),
        hud_toast(&theme, "Achievement Unlocked", "Zero dropped frames", theme.success()),
    ];
    let stats = app.mount_and_render(
        view,
        Constraints {
            max_width: 800.0,
            max_height: 400.0,
        },
    );
    assert!(stats.layouts_recomputed > 0);
    assert!(!app.display_list().commands.is_empty());
}
