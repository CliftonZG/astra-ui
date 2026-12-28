use super::*;
use crate::{AstraApp, Constraints, StyleSheet, ThemeTokens};

fn test_constraints() -> Constraints {
    Constraints {
        max_width: 480.0,
        max_height: 360.0,
    }
}

#[test]
fn evaluate_scroll_transition_resolves_all_phases_and_bounds() {
    let viewport = 500.0;

    let (top_phase, top_fx) = evaluate_scroll_transition(0.0, viewport);
    assert_eq!(top_phase, ScrollTransitionPhase::TopLeading);
    assert!(!top_phase.is_identity());
    assert!(top_fx.opacity < 0.5);
    assert!(top_fx.scale < 1.0);
    assert!(top_fx.offset_y < 0.0);
    assert!(top_fx.blur > 0.0);

    let (mid_phase, mid_fx) = evaluate_scroll_transition(250.0, viewport);
    assert_eq!(mid_phase, ScrollTransitionPhase::Identity);
    assert!(mid_phase.is_identity());
    assert_eq!(mid_fx, ScrollVisualEffect::identity());

    let (bot_phase, bot_fx) = evaluate_scroll_transition(500.0, viewport);
    assert_eq!(bot_phase, ScrollTransitionPhase::BottomTrailing);
    assert!((bot_fx.opacity - top_fx.opacity).abs() < 1e-4);
    assert!((bot_fx.scale - top_fx.scale).abs() < 1e-4);
    assert!((bot_fx.offset_y + top_fx.offset_y).abs() < 1e-4);
    assert!((bot_fx.blur - top_fx.blur).abs() < 1e-4);

    let (fallback_phase, fallback_fx) = evaluate_scroll_transition(10.0, 0.0);
    assert_eq!(fallback_phase, ScrollTransitionPhase::Identity);
    assert_eq!(fallback_fx, ScrollVisualEffect::identity());
}

#[test]
fn scroll_transition_view_mounts_and_applies_edge_opacity() {
    let mut next_id = 1;
    let edge_node = scroll_transition_view(10.0, 500.0, text("Row")).into_node(&mut next_id);
    let center_node = scroll_transition_view(250.0, 500.0, text("Row")).into_node(&mut next_id);

    assert!(edge_node.modifiers.opacity.unwrap_or(1.0) < 0.99);
    assert!((center_node.modifiers.opacity.unwrap_or(0.0) - 1.0).abs() < 1e-4);

    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let frame = app.mount_and_render(
        scroll_transition_view(20.0, 400.0, text("Scrolling item")),
        test_constraints(),
    );
    assert!(frame.layouts_recomputed > 0);
}

#[test]
fn phase_animator_cycles_wraps_and_resets() {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Pulse {
        Idle,
        Expand,
        Settle,
    }

    let mut anim = PhaseAnimator::new(vec![Pulse::Idle, Pulse::Expand, Pulse::Settle], 0.5);
    assert_eq!(*anim.current_phase(), Pulse::Idle);
    assert_eq!(anim.current_index, 0);

    // Partial step stays on Idle.
    assert_eq!(*anim.advance(0.25), Pulse::Idle);
    assert!((anim.phase_progress() - 0.5).abs() < 1e-4);

    // Crossing duration advances to Expand.
    assert_eq!(*anim.advance(0.30), Pulse::Expand);
    assert_eq!(anim.current_index, 1);

    // Multi-step jump wraps back to Idle (1 + 2 = 3 % 3 = 0).
    assert_eq!(*anim.advance(1.0), Pulse::Idle);
    assert_eq!(anim.current_index, 0);

    // Non-positive dt is a no-op.
    assert_eq!(*anim.advance(-1.0), Pulse::Idle);
    assert_eq!(*anim.advance(f32::NAN), Pulse::Idle);

    anim.advance(0.6);
    assert_eq!(*anim.current_phase(), Pulse::Expand);
    anim.reset();
    assert_eq!(*anim.current_phase(), Pulse::Idle);
    assert_eq!(anim.current_index, 0);
    assert!((anim.phase_progress() - 0.0).abs() < 1e-6);
}

#[test]
fn keyframe_sample_interpolates_multi_step_tracks_and_edge_cases() {
    let pulse = [(0.0, 0.0), (0.5, 10.0), (1.0, 0.0)];

    assert!((keyframe_sample(&pulse, -0.5, CubicBezier::LINEAR) - 0.0).abs() < 1e-4);
    assert!((keyframe_sample(&pulse, 0.25, CubicBezier::LINEAR) - 5.0).abs() < 1e-4);
    assert!((keyframe_sample(&pulse, 0.5, CubicBezier::LINEAR) - 10.0).abs() < 1e-4);
    assert!((keyframe_sample(&pulse, 0.75, CubicBezier::LINEAR) - 5.0).abs() < 1e-4);
    assert!((keyframe_sample(&pulse, 1.5, CubicBezier::LINEAR) - 0.0).abs() < 1e-4);

    // Curved interpolation (LINEAR_OUT_SLOW_IN rises faster than linear at midpoint).
    let curved_mid = keyframe_sample(&pulse, 0.25, CubicBezier::LINEAR_OUT_SLOW_IN);
    assert!(curved_mid > 5.0 && curved_mid < 10.0);

    // Empty and single-frame edge cases.
    assert_eq!(keyframe_sample(&[], 0.5, CubicBezier::LINEAR), 0.0);
    assert_eq!(keyframe_sample(&[(0.2, 42.0)], 0.9, CubicBezier::LINEAR), 42.0);
}

#[test]
fn redacted_renders_real_child_when_none_and_skeleton_when_some() {
    let theme = ThemeTokens::dark();
    let mut next_id = 1;

    let real_node = redacted(&theme, None, 140.0, 20.0, text("Secret API Key"))
        .into_node(&mut next_id);
    assert_eq!(real_node.kind.as_str(), "Text");
    assert_eq!(real_node.label.as_deref(), Some("Secret API Key"));

    let placeholder_node = redacted(
        &theme,
        Some(RedactionReason::Placeholder),
        140.0,
        20.0,
        text("Secret API Key"),
    )
    .into_node(&mut next_id);
    assert_eq!(placeholder_node.kind.as_str(), "Container");
    assert_eq!(placeholder_node.modifiers.width, Some(140.0));
    assert_eq!(placeholder_node.modifiers.height, Some(20.0));
    assert_eq!(placeholder_node.children[0].kind.as_str(), "Skeleton");

    let privacy_node = redacted(
        &theme,
        Some(RedactionReason::Privacy),
        140.0,
        20.0,
        text("Secret API Key"),
    )
    .into_node(&mut next_id);
    assert_eq!(privacy_node.modifiers.width, Some(140.0));
    assert_eq!(privacy_node.modifiers.height, Some(20.0));
    assert_eq!(privacy_node.children[0].kind.as_str(), "Skeleton");

    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    let frame = app.mount_and_render(
        redacted(&theme, Some(RedactionReason::Placeholder), 140.0, 20.0, text("Hidden")),
        test_constraints(),
    );
    assert!(frame.layouts_recomputed > 0);
}

#[test]
fn overlay_aligned_places_overlay_above_base_for_all_alignments() {
    let alignments = [
        OverlayAlign::TopLeading,
        OverlayAlign::TopTrailing,
        OverlayAlign::Center,
        OverlayAlign::BottomLeading,
        OverlayAlign::BottomTrailing,
    ];

    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    for align in alignments {
        let mut next_id = 1;
        let node = overlay_aligned(align, text("Base"), text("Badge")).into_node(&mut next_id);
        assert_eq!(node.kind.as_str(), "ZStack");
        assert_eq!(node.children.len(), 2);
        // Base is first (underneath), aligned overlay layer is second (on top).
        assert_eq!(node.children[0].kind.as_str(), "Text");
        assert_eq!(node.children[0].label.as_deref(), Some("Base"));
        assert_eq!(node.children[1].kind.as_str(), "VStack");

        let frame = app.mount_and_render(
            overlay_aligned(align, container(text("Base")).size(120.0, 60.0), dot(8.0)),
            test_constraints(),
        );
        assert!(frame.layouts_recomputed > 0);
    }
}

#[test]
fn background_aligned_places_bg_behind_base_for_all_alignments() {
    let alignments = [
        OverlayAlign::TopLeading,
        OverlayAlign::TopTrailing,
        OverlayAlign::Center,
        OverlayAlign::BottomLeading,
        OverlayAlign::BottomTrailing,
    ];

    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    for align in alignments {
        let mut next_id = 1;
        let node =
            background_aligned(align, text("Foreground"), dot(24.0)).into_node(&mut next_id);
        assert_eq!(node.kind.as_str(), "ZStack");
        assert_eq!(node.children.len(), 2);
        // Aligned background layer is first (underneath), base is second (on top).
        assert_eq!(node.children[0].kind.as_str(), "VStack");
        assert_eq!(node.children[1].kind.as_str(), "Text");
        assert_eq!(node.children[1].label.as_deref(), Some("Foreground"));

        let frame = app.mount_and_render(
            background_aligned(align, text("Foreground"), dot(24.0)),
            test_constraints(),
        );
        assert!(frame.layouts_recomputed > 0);
    }
}
