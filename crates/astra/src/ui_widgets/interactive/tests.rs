use super::*;

fn approx_eq(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

fn sample_style() -> InteractiveStyle {
    let base = SurfaceVisual::new([0.1, 0.1, 0.12, 1.0], [0.2, 0.2, 0.25, 1.0], 1.0, 1.0);
    let focus = SurfaceVisual::new([0.12, 0.12, 0.16, 1.0], [0.3, 0.6, 1.0, 1.0], 1.0, 1.0);
    let hover = SurfaceVisual::new([0.16, 0.16, 0.20, 1.0], [0.4, 0.4, 0.5, 1.0], 1.0, 1.02);
    let active = SurfaceVisual::new([0.08, 0.08, 0.10, 1.0], [0.5, 0.7, 1.0, 1.0], 0.95, 0.98);
    let disabled = SurfaceVisual::new([0.05, 0.05, 0.06, 0.5], [0.1, 0.1, 0.1, 0.3], 0.45, 1.0);

    InteractiveStyle::new(base)
        .focus_visible(focus)
        .hover(hover)
        .active(active)
        .disabled(disabled)
        .transition(0.2, CubicBezier::LINEAR)
}

#[test]
fn state_precedence_disabled_active_hover_focus_base() {
    let style = sample_style();

    // disabled beats everything
    assert_eq!(
        style.resolve(true, true, true, true),
        style.disabled.unwrap()
    );
    // active beats hover, focus, base
    assert_eq!(style.resolve(true, true, true, false), style.active.unwrap());
    // hover beats focus, base
    assert_eq!(style.resolve(true, false, true, false), style.hover.unwrap());
    // focus beats base
    assert_eq!(
        style.resolve(false, false, true, false),
        style.focus_visible.unwrap()
    );
    // resting falls back to base
    assert_eq!(style.resolve(false, false, false, false), style.base);

    // disabled with no explicit disabled override suppresses hover/active/focus and returns base
    let mut no_disabled = style;
    no_disabled.disabled = None;
    assert_eq!(no_disabled.resolve(true, true, true, true), no_disabled.base);

    // active=None falls through to hover when both pressed and hovered
    let mut no_active = style;
    no_active.active = None;
    assert_eq!(
        no_active.resolve(true, true, true, false),
        no_active.hover.unwrap()
    );
}

#[test]
fn surface_visual_lerp_interpolates_colors_opacity_and_scale() {
    let a = SurfaceVisual::new([0.0, 0.2, 0.4, 0.5], [0.2, 0.2, 0.2, 1.0], 0.4, 0.9);
    let b = SurfaceVisual::new([1.0, 0.6, 0.8, 1.0], [0.8, 0.4, 0.6, 0.0], 1.0, 1.1);

    let mid = a.lerp(b, 0.5);
    assert!(approx_eq(mid.bg[0], 0.5));
    assert!(approx_eq(mid.bg[1], 0.4));
    assert!(approx_eq(mid.bg[2], 0.6));
    assert!(approx_eq(mid.bg[3], 0.75));
    assert!(approx_eq(mid.border[0], 0.5));
    assert!(approx_eq(mid.border[3], 0.5));
    assert!(approx_eq(mid.opacity, 0.7));
    assert!(approx_eq(mid.scale, 1.0));

    // By-value and clamping checks
    assert_eq!(a.lerp(b, -1.0), a);
    assert_eq!(a.lerp(b, 2.5), b);
    assert_eq!(a.lerp(b, f32::NAN), a);
    assert_eq!(<SurfaceVisual as Lerp>::lerp(a, b, 0.5), mid);
}

#[test]
fn sample_transition_respects_curve_and_reduced_motion() {
    let style = sample_style();
    let from = style.base;
    let to = style.hover.unwrap();

    // Linear 0.2s transition at 0.1s -> exact midpoint
    let half = style.sample_transition(from, to, 0.1);
    assert!(approx_eq(half.scale, 1.01));
    assert!(approx_eq(half.bg[0], 0.13));

    // RespectOs snaps when OS reduced motion is active
    let snapped_os = style.sample_transition_with_os_motion(from, to, 0.0, true);
    assert_eq!(snapped_os, to);

    // AlwaysInstant snaps even when OS reduced motion is false
    let instant = style.with_reduced_motion(ReducedMotionPolicy::AlwaysInstant);
    assert_eq!(instant.sample_transition(from, to, 0.0), to);

    // AlwaysFull animates even when OS reduced motion is true
    let full = style.with_reduced_motion(ReducedMotionPolicy::AlwaysFull);
    let half_full = full.sample_transition_with_os_motion(from, to, 0.1, true);
    assert!(approx_eq(half_full.scale, 1.01));
}

#[test]
fn scroll_trigger_progress_clamping_and_edge_cases() {
    let trigger = ScrollTrigger::new(100.0, 300.0);

    assert!(approx_eq(trigger.progress(-50.0), 0.0));
    assert!(approx_eq(trigger.progress(100.0), 0.0));
    assert!(approx_eq(trigger.progress(200.0), 0.5));
    assert!(approx_eq(trigger.progress(300.0), 1.0));
    assert!(approx_eq(trigger.progress(999.0), 1.0));
    assert!(approx_eq(trigger.progress(f32::NAN), 0.0));
    assert!(approx_eq(trigger.progress(f32::INFINITY), 1.0));
    assert!(approx_eq(trigger.progress(f32::NEG_INFINITY), 0.0));

    // Degenerate zero-span trigger snaps cleanly at start_px
    let instant = ScrollTrigger::new(200.0, 200.0);
    assert!(approx_eq(instant.progress(199.9), 0.0));
    assert!(approx_eq(instant.progress(200.0), 1.0));
}

#[test]
fn scroll_trigger_parallax_reveal_and_pinning() {
    let trigger = ScrollTrigger::pinned(100.0, 500.0);

    // Pinning bounds
    assert!(!trigger.is_pinned(99.9));
    assert!(trigger.is_pinned(100.0));
    assert!(trigger.is_pinned(300.0));
    assert!(trigger.is_pinned(500.0));
    assert!(!trigger.is_pinned(500.1));

    // Unpinned trigger never pins
    assert!(!trigger.with_pin(false).is_pinned(300.0));

    // Parallax clamps outside [start_px, end_px] and scales linearly inside
    assert!(approx_eq(trigger.parallax_offset(50.0, 0.5), 0.0));
    assert!(approx_eq(trigger.parallax_offset(300.0, 0.5), 100.0));
    assert!(approx_eq(trigger.parallax_offset(300.0, -0.25), -50.0));
    assert!(approx_eq(trigger.parallax_offset(900.0, 0.5), 200.0));
    assert!(approx_eq(trigger.parallax_offset(300.0, f32::NAN), 0.0));

    // Reveal opacity endpoints and monotonicity
    let start_alpha = trigger.reveal_opacity(100.0);
    let mid_alpha = trigger.reveal_opacity(300.0);
    let end_alpha = trigger.reveal_opacity(500.0);
    assert!(approx_eq(start_alpha, 0.0));
    assert!(mid_alpha > 0.0 && mid_alpha < 1.0);
    assert!(approx_eq(end_alpha, 1.0));
    assert!(approx_eq(
        trigger.eased_progress(300.0, CubicBezier::LINEAR),
        0.5
    ));
}

#[test]
fn interactive_card_and_scroll_reveal_builders_mount_cleanly() {
    let theme = ThemeTokens::dark();
    let style = sample_style();

    let mut next_id = 1;
    let card_node = interactive_card(
        &theme,
        &style,
        false,
        false,
        true,
        false,
        text("Focusable Card"),
    )
    .into_node(&mut next_id);
    assert_eq!(
        card_node.modifiers.background,
        Some(style.focus_visible.unwrap().bg)
    );
    assert_eq!(
        card_node.modifiers.border,
        Some((2.0, style.focus_visible.unwrap().border))
    );
    assert_eq!(card_node.modifiers.enabled, Some(true));

    let trigger = ScrollTrigger::new(0.0, 200.0);
    let mut next_id = 1;
    let revealed = scroll_reveal(text("Hero"), 100.0, &trigger).into_node(&mut next_id);
    let alpha = revealed.modifiers.opacity.expect("opacity set");
    assert!(alpha > 0.0 && alpha < 1.0);
    assert!(revealed.modifiers.padding_edges.is_some());

    // Mount both in AstraApp to verify end-to-end pipeline compatibility
    let mut app = AstraApp::new(theme, StyleSheet::default());
    let root = vstack(12.0)
        .push(interactive_card(
            &ThemeTokens::dark(),
            &style,
            true,
            false,
            false,
            false,
            text("Hovered"),
        ))
        .push(scroll_reveal(text("Revealed"), 200.0, &trigger));
    let frame = app.mount_and_render(
        root,
        Constraints {
            max_width: 600.0,
            max_height: 400.0,
        },
    );
    assert!(frame.layouts_recomputed > 0);
}
