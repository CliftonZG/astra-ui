use super::*;
use astra_render::Rect;
use astra_style_layout::Constraints;

fn viewport() -> Constraints {
    Constraints {
        max_width: 800.0,
        max_height: 600.0,
    }
}

#[test]
fn animated_visibility_transition_mount_exit_and_hide_lifecycle() {
    let enter = EnterTransition::fade_in().combine(EnterTransition::slide_in_vertically(20.0));
    let exit = ExitTransition::fade_out().combine(ExitTransition::slide_out_vertically(-16.0));

    // Hidden collapses immediately to zero size.
    let mut id = 1;
    let hidden = animated_visibility_transition(
        AnimatedVisibilityState::Hidden,
        0.0,
        enter,
        exit,
        text("Panel"),
    )
    .into_node(&mut id);
    assert_eq!(hidden.modifiers.width, Some(0.0));
    assert_eq!(hidden.modifiers.height, Some(0.0));

    // Entering starts transparent with full vertical slide padding.
    let mut id = 1;
    let entering_start = animated_visibility_transition(
        AnimatedVisibilityState::Entering,
        0.0,
        enter,
        exit,
        text("Panel"),
    )
    .into_node(&mut id);
    assert_eq!(entering_start.modifiers.opacity, Some(0.0));
    assert_eq!(
        entering_start.modifiers.padding_edges,
        Some([20.0, 0.0, 0.0, 0.0])
    );

    // Visible settles at full opacity and zero slide padding.
    let mut id = 1;
    let visible = animated_visibility_transition(
        AnimatedVisibilityState::Visible,
        1.0,
        enter,
        exit,
        text("Panel"),
    )
    .into_node(&mut id);
    assert_eq!(visible.modifiers.opacity, Some(1.0));
    assert_eq!(visible.modifiers.padding_edges, Some([0.0, 0.0, 0.0, 0.0]));

    // Exiting stays mounted while progress < 1.0 with partial opacity and exit slide offset.
    let mut id = 1;
    let exiting_mid = animated_visibility_transition(
        AnimatedVisibilityState::Exiting,
        0.5,
        enter,
        exit,
        text("Panel"),
    )
    .into_node(&mut id);
    let mid_alpha = exiting_mid.modifiers.opacity.expect("exiting opacity");
    assert!(mid_alpha > 0.0 && mid_alpha < 1.0);
    let mid_pad = exiting_mid
        .modifiers
        .padding_edges
        .expect("exiting slide padding");
    assert_eq!(mid_pad[0], 0.0);
    assert!(mid_pad[2] > 0.0 && mid_pad[2] < 16.0);

    // Exiting collapses once progress reaches 1.0.
    let mut id = 1;
    let exiting_done = animated_visibility_transition(
        AnimatedVisibilityState::Exiting,
        1.0,
        enter,
        exit,
        text("Panel"),
    )
    .into_node(&mut id);
    assert_eq!(exiting_done.modifiers.width, Some(0.0));
    assert_eq!(exiting_done.modifiers.height, Some(0.0));
}

#[test]
fn animated_visibility_transition_respects_reduced_motion_policy() {
    let enter = EnterTransition::fade_in().combine(EnterTransition::slide_in_vertically(24.0));
    let exit = ExitTransition::fade_out();

    // Reduced motion snaps Entering at progress=0.0 directly to full opacity and zero padding.
    let mut id = 1;
    let snapped_enter = animated_visibility_transition_with_policy(
        AnimatedVisibilityState::Entering,
        0.0,
        enter,
        exit,
        ReducedMotionPolicy::RespectOs,
        true,
        text("Instant"),
    )
    .into_node(&mut id);
    assert_eq!(snapped_enter.modifiers.opacity, Some(1.0));
    assert_eq!(
        snapped_enter.modifiers.padding_edges,
        Some([0.0, 0.0, 0.0, 0.0])
    );

    // Reduced motion snaps Exiting at progress=0.0 directly to collapsed state.
    let mut id = 1;
    let snapped_exit = animated_visibility_transition_with_policy(
        AnimatedVisibilityState::Exiting,
        0.0,
        enter,
        exit,
        ReducedMotionPolicy::AlwaysInstant,
        false,
        text("Instant"),
    )
    .into_node(&mut id);
    assert_eq!(snapped_exit.modifiers.width, Some(0.0));
    assert_eq!(snapped_exit.modifiers.height, Some(0.0));
}

#[test]
fn crossfade_mounts_dual_layers_and_renders() {
    let mut id = 1;
    let mid_node = crossfade(0.15, 0.30, text("Old"), text("New")).into_node(&mut id);
    assert_eq!(mid_node.children.len(), 2);

    let prev_alpha = mid_node.children[0].modifiers.opacity.expect("prev alpha");
    let next_alpha = mid_node.children[1].modifiers.opacity.expect("next alpha");
    assert!(prev_alpha > 0.0 && prev_alpha < 1.0);
    assert!(next_alpha > 0.0 && next_alpha < 1.0);
    assert!((prev_alpha + next_alpha - 1.0).abs() < 1e-5);

    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    app.mount_and_render(crossfade(0.15, 0.30, text("Old"), text("New")), viewport());
    assert!(!app.display_list().commands.is_empty());
}

#[test]
fn animated_content_keyed_dual_mount_swap_and_renders() {
    let enter = EnterTransition::fade_in()
        .combine(EnterTransition::slide_in_horizontally(30.0))
        .combine(EnterTransition::scale_in(0.92));
    let exit = ExitTransition::fade_out().combine(ExitTransition::slide_out_vertically(12.0));

    let mut id = 1;
    let node = animated_content(0.1, 0.4, enter, exit, text("Step 1"), text("Step 2"))
        .into_node(&mut id);
    assert_eq!(node.children.len(), 2);

    let exit_key = node.children[0].modifiers.key.as_deref();
    let enter_key = node.children[1].modifiers.key.as_deref();
    assert!(exit_key.is_some());
    assert!(enter_key.is_some());
    assert_ne!(exit_key, enter_key);

    let exit_pad = node.children[0].modifiers.padding_edges.expect("exit pad");
    let enter_pad = node.children[1].modifiers.padding_edges.expect("enter pad");
    assert!(exit_pad[0] > 0.0);
    assert!(enter_pad[3] > 0.0);

    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    app.mount_and_render(
        animated_content(0.2, 0.4, enter, exit, text("Step 1"), text("Step 2")),
        viewport(),
    );
    assert!(!app.display_list().commands.is_empty());
}

#[test]
fn content_size_animator_converges_with_spring_physics() {
    let mut animator = ContentSizeAnimator::new(120.0, 48.0, SpringSpec::SMOOTH);
    assert!(animator.is_settled());
    assert_eq!(animator.current, [120.0, 48.0]);

    animator.set_target(320.0, 180.0);
    assert!(!animator.is_settled());

    let first = animator.step(1.0 / 60.0);
    assert!(first[0] > 120.0 && first[0] < 320.0);
    assert!(first[1] > 48.0 && first[1] < 180.0);

    for _ in 0..600 {
        animator.step(1.0 / 60.0);
        if animator.is_settled() {
            break;
        }
    }
    assert!(animator.is_settled());
    assert_eq!(animator.current, [320.0, 180.0]);
}

#[test]
fn content_size_animator_snaps_under_reduced_motion() {
    let mut animator = ContentSizeAnimator::new(100.0, 40.0, SpringSpec::BOUNCY);
    animator.set_target(260.0, 140.0);
    assert!(!animator.is_settled());

    let snapped = animator.step_with_policy(1.0 / 60.0, ReducedMotionPolicy::RespectOs, true);
    assert_eq!(snapped, [260.0, 140.0]);
    assert!(animator.is_settled());
}

#[test]
fn shared_transition_scope_interpolates_geometry_and_handles_missing_keys() {
    let mut scope = SharedTransitionScope::new();
    let origin = Rect::new(10.0, 20.0, 100.0, 50.0);
    let target = Rect::new(110.0, 220.0, 300.0, 150.0);

    scope.record_origin("hero-card", origin);
    assert_eq!(
        scope.interpolated_rect("hero-card", 0.5, CubicBezier::LINEAR),
        None
    );

    scope.record_target("hero-card", target);
    assert_eq!(
        scope.interpolated_rect("hero-card", 0.0, CubicBezier::LINEAR),
        Some(origin)
    );
    assert_eq!(
        scope.interpolated_rect("hero-card", 1.0, CubicBezier::LINEAR),
        Some(target)
    );

    let mid = scope
        .interpolated_rect("hero-card", 0.5, CubicBezier::LINEAR)
        .expect("interpolated rect");
    assert!((mid.x - 60.0).abs() < 1e-4);
    assert!((mid.y - 120.0).abs() < 1e-4);
    assert!((mid.width - 200.0).abs() < 1e-4);
    assert!((mid.height - 100.0).abs() < 1e-4);

    let eased_mid = scope
        .interpolated_rect("hero-card", 0.5, CubicBezier::FAST_OUT_SLOW_IN)
        .expect("eased rect");
    assert!(eased_mid.x > mid.x);
    assert!(eased_mid.width > mid.width);
}
