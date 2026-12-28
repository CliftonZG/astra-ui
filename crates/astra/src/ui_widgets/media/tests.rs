use super::*;
use astra_render::{DisplayList, DrawCommand, Rect};

#[test]
fn svg_path_parses_absolute_m_l_h_v_z() {
    let segs = parse_svg_path("M 0 0 L 10 0 H 20 V 15 Z");
    assert_eq!(
        segs,
        vec![
            SvgSegment::MoveTo { x: 0.0, y: 0.0 },
            SvgSegment::LineTo { x: 10.0, y: 0.0 },
            SvgSegment::LineTo { x: 20.0, y: 0.0 },
            SvgSegment::LineTo { x: 20.0, y: 15.0 },
            SvgSegment::Close,
        ]
    );
}

#[test]
fn svg_path_parses_relative_commands_and_implicit_lineto() {
    let segs = parse_svg_path("m 4 6 6 0 h 5 v -2 l -3 4 z");
    assert_eq!(
        segs,
        vec![
            SvgSegment::MoveTo { x: 4.0, y: 6.0 },
            SvgSegment::LineTo { x: 10.0, y: 6.0 },
            SvgSegment::LineTo { x: 15.0, y: 6.0 },
            SvgSegment::LineTo { x: 15.0, y: 4.0 },
            SvgSegment::LineTo { x: 12.0, y: 8.0 },
            SvgSegment::Close,
        ]
    );
}

#[test]
fn svg_path_parses_cubic_and_quadratic_beziers() {
    let segs = parse_svg_path("M0,0 C10,0 10,20 20,20 q5,-10 10,0");
    assert_eq!(
        segs,
        vec![
            SvgSegment::MoveTo { x: 0.0, y: 0.0 },
            SvgSegment::CubicTo {
                x1: 10.0,
                y1: 0.0,
                x2: 10.0,
                y2: 20.0,
                x: 20.0,
                y: 20.0,
            },
            SvgSegment::QuadTo {
                x1: 25.0,
                y1: 10.0,
                x: 30.0,
                y: 20.0,
            },
        ]
    );
}

#[test]
fn svg_emit_produces_line_and_cubic_bezier_commands() {
    let segs = parse_svg_path("M 0 0 L 10 0 Q 15 10 20 0 C 25 5 25 15 20 20 Z");
    let mut dl = DisplayList::new();
    let col = ColorRgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    emit_svg_segments(&segs, Rect::new(5.0, 5.0, 40.0, 40.0), 2.0, col, &mut dl);

    let lines = dl
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::Line { .. }))
        .count();
    let cubics = dl
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::CubicBezier { .. }))
        .count();
    assert_eq!(lines, 2, "expected initial LineTo + Close segment");
    assert_eq!(cubics, 2, "expected elevated QuadTo + CubicTo");
}

#[test]
fn video_surface_state_toggle_progress_and_loop() {
    let mut state = VideoSurfaceState::new(10.0);
    assert!(state.playing);
    assert!(state.looping);
    assert!(state.muted);
    assert!((state.progress() - 0.0).abs() < f32::EPSILON);

    state.advance(4.0);
    assert!((state.progress() - 0.4).abs() < 1e-5);

    state.advance(8.0);
    assert!((state.position_secs - 2.0).abs() < 1e-5);

    state.toggle_play();
    assert!(!state.playing);
    state.advance(3.0);
    assert!((state.position_secs - 2.0).abs() < 1e-5);

    let zero = VideoSurfaceState::default();
    assert!((zero.progress() - 0.0).abs() < f32::EPSILON);
}

#[test]
fn font_variation_clamping_and_presets() {
    let clamped = FontVariation::new(1500.0, -120.0, f32::NAN).clamped();
    assert!((clamped.wght - 1000.0).abs() < f32::EPSILON);
    assert!((clamped.slnt - (-90.0)).abs() < f32::EPSILON);
    assert!((clamped.wdth - 100.0).abs() < f32::EPSILON);

    let inter = CustomFontSpec::inter_display().with_bytes_len(262_144);
    assert_eq!(inter.family, "Inter Display");
    assert_eq!(inter.bytes_len, 262_144);
    assert!((inter.variation.wght - 650.0).abs() < f32::EPSILON);

    let flex = CustomFontSpec::roboto_flex_hero();
    assert_eq!(flex.family, "Roboto Flex");
    assert!(flex.variation.wght >= 800.0);
    assert!(flex.variation.wdth > 100.0);
}

#[test]
fn video_hero_and_svg_view_mount_and_render() {
    let theme = ThemeTokens::dark();
    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    let view = col![12.0;
        video_hero(
            &theme,
            42,
            640.0,
            360.0,
            true,
            || {},
            txt!("Editorial Hero").font_size(24.0).bold(),
        ),
        svg_view(
            "__test_media_svg_icon",
            32.0,
            32.0,
            "M 4 16 L 16 4 L 28 16 Z",
            2.0,
            [1.0, 1.0, 1.0, 1.0],
        ),
    ];
    let stats = app.mount_and_render(
        view,
        Constraints {
            max_width: 720.0,
            max_height: 500.0,
        },
    );
    assert!(stats.layouts_recomputed > 0);
    assert!(!app.display_list().commands.is_empty());
}
