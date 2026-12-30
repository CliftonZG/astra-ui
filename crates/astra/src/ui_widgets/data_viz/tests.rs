use super::*;
use crate::{AstraApp, Constraints, StyleSheet, ThemeTokens};
use astra_render::DrawCommand;

fn viewport() -> Constraints {
    Constraints {
        max_width: 600.0,
        max_height: 400.0,
    }
}

#[test]
fn data_table_renders_headers_rows_and_striping() {
    let theme = ThemeTokens::dark();
    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    let rows = vec![
        vec!["alpha".into(), "running".into(), "12 ms".into()],
        vec!["beta".into(), "idle".into()],
    ];
    app.mount_and_render(
        data_table(&theme, &["Service", "Status", "Latency"], &rows, true),
        viewport(),
    );
    let dl = app.display_list();
    let hairlines = dl
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::Hairline { .. }))
        .count();
    assert!(hairlines >= 2, "expected header and row hairline dividers");
    assert!(dl.commands.len() >= 8);
}

#[test]
fn bar_chart_emits_guides_and_bars() {
    clear_canvas_painters();
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    app.mount_and_render(
        bar_chart(
            "dv_bar_test",
            260.0,
            140.0,
            &[("Q1", 12.0), ("Q2", 28.0), ("Q3", 18.0)],
            [0.24, 0.56, 0.96, 1.0],
        ),
        viewport(),
    );
    let dl = app.display_list();
    let hairlines = dl
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::Hairline { .. }))
        .count();
    let bars = dl
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::RoundedRect { .. }))
        .count();
    assert!(hairlines >= 4, "expected horizontal guides and baseline");
    assert!(bars >= 3, "expected one rounded bar per data point");
    clear_canvas_painters();
}

#[test]
fn line_chart_emits_gridlines_curves_and_dots() {
    clear_canvas_painters();
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    app.mount_and_render(
        line_chart(
            "dv_line_test",
            260.0,
            140.0,
            &[10.0, 24.0, 18.0, 32.0],
            [0.12, 0.82, 0.54, 1.0],
        ),
        viewport(),
    );
    let dl = app.display_list();
    let curves = dl
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::CubicBezier { .. }))
        .count();
    let dots = dl
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::Circle { .. }))
        .count();
    let hairlines = dl
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::Hairline { .. }))
        .count();
    assert_eq!(curves, 3);
    assert_eq!(dots, 4);
    assert!(hairlines >= 4);
    clear_canvas_painters();
}

#[test]
fn donut_chart_emits_radial_line_segments() {
    clear_canvas_painters();
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    app.mount_and_render(
        donut_chart(
            "dv_donut_test",
            160.0,
            160.0,
            &[
                (60.0, [0.24, 0.56, 0.96, 1.0]),
                (40.0, [0.94, 0.42, 0.24, 1.0]),
            ],
        ),
        viewport(),
    );
    let dl = app.display_list();
    let segments = dl
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::Line { .. }))
        .count();
    assert!(segments >= 32, "expected radial Line segments for donut ring");
    clear_canvas_painters();
}
