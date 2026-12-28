#![forbid(unsafe_code)]
//! Opt-in Jetpack Compose-inspired animation and transition primitives backed by `astra_animation`.
//!
//! Provides declarative [`EnterTransition`] / [`ExitTransition`] presets, lifecycle-aware
//! [`animated_visibility_transition`], dual-layer [`crossfade`] and keyed [`animated_content`],
//! spring-driven [`ContentSizeAnimator`] (`Modifier.animateContentSize()`), and
//! [`SharedTransitionScope`] for `.key()` shared-element geometry interpolation.

use crate::prelude::*;
use astra_animation::{AnimatedVisibilityState, Lerp, SpringState};
use astra_render::Rect;
use std::collections::HashMap;

/// Declarative enter transition specification (Jetpack Compose `EnterTransition`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnterTransition {
    /// Whether opacity fades from `0.0` to `1.0` during entrance.
    pub fade: bool,
    /// Initial vertical offset in logical pixels that eases toward `0.0`.
    pub slide_y: f32,
    /// Initial horizontal offset in logical pixels that eases toward `0.0`.
    pub slide_x: f32,
    /// Initial scale factor (`1.0` means no scaling).
    pub scale_from: f32,
}

impl EnterTransition {
    /// Identity enter transition with no fade, slide, or scale.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            fade: false,
            slide_y: 0.0,
            slide_x: 0.0,
            scale_from: 1.0,
        }
    }

    /// Fades content in from transparent (`0.0`) to opaque (`1.0`).
    #[must_use]
    pub const fn fade_in() -> Self {
        Self {
            fade: true,
            slide_y: 0.0,
            slide_x: 0.0,
            scale_from: 1.0,
        }
    }

    /// Slides content vertically from `px` logical pixels into its resting position.
    #[must_use]
    pub const fn slide_in_vertically(px: f32) -> Self {
        Self {
            fade: false,
            slide_y: px,
            slide_x: 0.0,
            scale_from: 1.0,
        }
    }

    /// Slides content horizontally from `px` logical pixels into its resting position.
    #[must_use]
    pub const fn slide_in_horizontally(px: f32) -> Self {
        Self {
            fade: false,
            slide_y: 0.0,
            slide_x: px,
            scale_from: 1.0,
        }
    }

    /// Scales content in from `from` toward `1.0`.
    #[must_use]
    pub const fn scale_in(from: f32) -> Self {
        Self {
            fade: false,
            slide_y: 0.0,
            slide_x: 0.0,
            scale_from: from,
        }
    }

    /// Combines two enter transitions, enabling fade if either enables it, summing slide offsets,
    /// and multiplying scale factors.
    #[must_use]
    pub fn combine(self, other: Self) -> Self {
        Self {
            fade: self.fade || other.fade,
            slide_y: self.slide_y + other.slide_y,
            slide_x: self.slide_x + other.slide_x,
            scale_from: self.scale_from * other.scale_from,
        }
    }
}

impl Default for EnterTransition {
    fn default() -> Self {
        Self::fade_in()
    }
}

/// Declarative exit transition specification (Jetpack Compose `ExitTransition`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExitTransition {
    /// Whether opacity fades from `1.0` to `0.0` during exit.
    pub fade: bool,
    /// Target vertical offset in logical pixels reached at exit completion.
    pub slide_y: f32,
    /// Target horizontal offset in logical pixels reached at exit completion.
    pub slide_x: f32,
    /// Target scale factor reached at exit completion (`1.0` means no scaling).
    pub scale_from: f32,
}

impl ExitTransition {
    /// Identity exit transition with no fade, slide, or scale.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            fade: false,
            slide_y: 0.0,
            slide_x: 0.0,
            scale_from: 1.0,
        }
    }

    /// Fades content out from opaque (`1.0`) to transparent (`0.0`).
    #[must_use]
    pub const fn fade_out() -> Self {
        Self {
            fade: true,
            slide_y: 0.0,
            slide_x: 0.0,
            scale_from: 1.0,
        }
    }

    /// Slides content vertically toward `px` logical pixels as it exits.
    #[must_use]
    pub const fn slide_out_vertically(px: f32) -> Self {
        Self {
            fade: false,
            slide_y: px,
            slide_x: 0.0,
            scale_from: 1.0,
        }
    }

    /// Slides content horizontally toward `px` logical pixels as it exits.
    #[must_use]
    pub const fn slide_out_horizontally(px: f32) -> Self {
        Self {
            fade: false,
            slide_y: 0.0,
            slide_x: px,
            scale_from: 1.0,
        }
    }

    /// Scales content out toward `to` as it exits.
    #[must_use]
    pub const fn scale_out(to: f32) -> Self {
        Self {
            fade: false,
            slide_y: 0.0,
            slide_x: 0.0,
            scale_from: to,
        }
    }

    /// Combines two exit transitions, enabling fade if either enables it, summing slide offsets,
    /// and multiplying scale factors.
    #[must_use]
    pub fn combine(self, other: Self) -> Self {
        Self {
            fade: self.fade || other.fade,
            slide_y: self.slide_y + other.slide_y,
            slide_x: self.slide_x + other.slide_x,
            scale_from: self.scale_from * other.scale_from,
        }
    }
}

impl Default for ExitTransition {
    fn default() -> Self {
        Self::fade_out()
    }
}

/// Lifecycle-aware Jetpack Compose `AnimatedVisibility` driven by [`AnimatedVisibilityState`].
///
/// Keeps `Exiting` subtrees mounted until `progress >= 1.0`, applies eased opacity and directional
/// slide padding from `enter` / `exit`, and collapses to a zero-size node when `Hidden`.
#[must_use]
pub fn animated_visibility_transition(
    state: AnimatedVisibilityState,
    progress: f32,
    enter: EnterTransition,
    exit: ExitTransition,
    child: impl View + 'static,
) -> impl View {
    animated_visibility_transition_with_policy(
        state,
        progress,
        enter,
        exit,
        ReducedMotionPolicy::AlwaysFull,
        false,
        child,
    )
}

/// Variant of [`animated_visibility_transition`] honoring a [`ReducedMotionPolicy`].
#[must_use]
pub fn animated_visibility_transition_with_policy(
    state: AnimatedVisibilityState,
    progress: f32,
    enter: EnterTransition,
    exit: ExitTransition,
    policy: ReducedMotionPolicy,
    os_reduced_motion: bool,
    child: impl View + 'static,
) -> impl View {
    let t = effective_progress(progress, policy, os_reduced_motion);
    let eased = CubicBezier::FAST_OUT_SLOW_IN.sample(t);

    let (mounted, alpha, offset_x, offset_y) = match state {
        AnimatedVisibilityState::Hidden => (false, 0.0, 0.0, 0.0),
        AnimatedVisibilityState::Visible => (true, 1.0, 0.0, 0.0),
        AnimatedVisibilityState::Entering => {
            let (a, ox, oy) = enter_frame(enter, eased);
            (true, a, ox, oy)
        }
        AnimatedVisibilityState::Exiting => {
            if t >= 1.0 {
                (false, 0.0, 0.0, 0.0)
            } else {
                let (a, ox, oy) = exit_frame(exit, eased);
                (true, a, ox, oy)
            }
        }
    };

    let [top, right, bottom, left] = slide_padding_edges(offset_x, offset_y);
    either_view(
        mounted,
        move || {
            container(child)
                .pad_edges(top, right, bottom, left)
                .opacity(alpha)
                .fill_width()
        },
        || container(spacer()).width(0.0).height(0.0),
    )
}

/// Jetpack Compose `Crossfade`: simultaneously fades out `prev` and fades in `next` inside a
/// `zstack()`.
#[must_use]
pub fn crossfade(
    elapsed_secs: f32,
    duration_secs: f32,
    prev: impl View + 'static,
    next: impl View + 'static,
) -> impl View {
    let t = normalized_time(elapsed_secs, duration_secs);
    let eased = CubicBezier::FAST_OUT_SLOW_IN.sample(t);
    let prev_alpha = (1.0 - eased).clamp(0.0, 1.0);
    let next_alpha = eased.clamp(0.0, 1.0);

    zstack()
        .push(container(prev).opacity(prev_alpha).fill_width())
        .push(container(next).opacity(next_alpha).fill_width())
}

/// Jetpack Compose `AnimatedContent`: keyed dual-mounted content swap applying `exit` to `prev`
/// and `enter` to `next` inside a `zstack()`.
#[must_use]
pub fn animated_content(
    elapsed_secs: f32,
    duration_secs: f32,
    enter: EnterTransition,
    exit: ExitTransition,
    prev: impl View + 'static,
    next: impl View + 'static,
) -> impl View {
    let t = normalized_time(elapsed_secs, duration_secs);
    let eased = CubicBezier::FAST_OUT_SLOW_IN.sample(t);

    let (exit_alpha, exit_ox, exit_oy) = exit_frame(exit, eased);
    let [et, er, eb, el] = slide_padding_edges(exit_ox, exit_oy);

    let (enter_alpha, enter_ox, enter_oy) = enter_frame(enter, eased);
    let [nt, nr, nb, nl] = slide_padding_edges(enter_ox, enter_oy);

    zstack()
        .push(
            container(prev)
                .pad_edges(et, er, eb, el)
                .opacity(exit_alpha)
                .fill_width()
                .key("animated-content-exit"),
        )
        .push(
            container(next)
                .pad_edges(nt, nr, nb, nl)
                .opacity(enter_alpha)
                .fill_width()
                .key("animated-content-enter"),
        )
}

/// Spring-driven 2D content size animator corresponding to Compose `Modifier.animateContentSize()`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContentSizeAnimator {
    /// Current animated `[width, height]` in logical pixels.
    pub current: [f32; 2],
    /// Target `[width, height]` in logical pixels.
    pub target: [f32; 2],
    /// Spring physics specification driving both axes.
    pub spec: SpringSpec,
    spring_x: SpringState,
    spring_y: SpringState,
}

impl ContentSizeAnimator {
    /// Creates a settled size animator at `[initial_w, initial_h]`.
    #[must_use]
    pub fn new(initial_w: f32, initial_h: f32, mut spec: SpringSpec) -> Self {
        let w = sanitize_non_negative(initial_w);
        let h = sanitize_non_negative(initial_h);
        // Logical pixel sizes need a sub-pixel settle threshold so springs don't spin at <0.01 px/s.
        spec.visibility_threshold = spec.visibility_threshold.max(0.05);
        Self {
            current: [w, h],
            target: [w, h],
            spec,
            spring_x: SpringState::new(w),
            spring_y: SpringState::new(h),
        }
    }

    /// Updates the target `[width, height]` without resetting current size or velocity.
    pub fn set_target(&mut self, w: f32, h: f32) {
        let tw = sanitize_non_negative(w);
        let th = sanitize_non_negative(h);
        self.target = [tw, th];
        self.spring_x.set_target(tw);
        self.spring_y.set_target(th);
    }

    /// Immediately snaps both axes to `[w, h]` with zero velocity.
    pub fn snap_to(&mut self, w: f32, h: f32) {
        let tw = sanitize_non_negative(w);
        let th = sanitize_non_negative(h);
        self.current = [tw, th];
        self.target = [tw, th];
        self.spring_x.snap_to(tw);
        self.spring_y.snap_to(th);
    }

    /// Advances both spring axes by `dt_secs` and returns the updated `[width, height]`.
    pub fn step(&mut self, dt_secs: f32) -> [f32; 2] {
        self.sync_targets();
        self.spring_x.step(self.spec, dt_secs);
        self.spring_y.step(self.spec, dt_secs);
        self.current = [
            sanitize_non_negative(self.spring_x.value),
            sanitize_non_negative(self.spring_y.value),
        ];
        self.current
    }

    /// Advances both spring axes by `dt_secs`, snapping immediately to `target` when
    /// `policy` dictates reduced motion.
    pub fn step_with_policy(
        &mut self,
        dt_secs: f32,
        policy: ReducedMotionPolicy,
        os_reduced_motion: bool,
    ) -> [f32; 2] {
        if policy.should_snap(os_reduced_motion) {
            self.snap_to(self.target[0], self.target[1]);
            return self.current;
        }
        self.step(dt_secs)
    }

    /// Returns `true` when both width and height springs have settled at `target`.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        let tw = sanitize_non_negative(self.target[0]);
        let th = sanitize_non_negative(self.target[1]);
        self.spring_x.target == tw
            && self.spring_y.target == th
            && self.spring_x.is_settled(self.spec)
            && self.spring_y.is_settled(self.spec)
    }

    #[inline]
    fn sync_targets(&mut self) {
        let tw = sanitize_non_negative(self.target[0]);
        let th = sanitize_non_negative(self.target[1]);
        self.target = [tw, th];
        if (self.spring_x.target - tw).abs() > f32::EPSILON {
            self.spring_x.set_target(tw);
        }
        if (self.spring_y.target - th).abs() > f32::EPSILON {
            self.spring_y.set_target(th);
        }
    }
}

/// Shared-element geometry tracker for `.key()` transitions across layout states
/// (Jetpack Compose `SharedTransitionScope`).
#[derive(Debug, Clone, Default)]
pub struct SharedTransitionScope {
    origins: HashMap<String, Rect>,
    targets: HashMap<String, Rect>,
}

impl SharedTransitionScope {
    /// Creates an empty shared-element transition scope.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the origin bounds for a keyed shared element.
    pub fn record_origin(&mut self, key: impl Into<String>, rect: Rect) {
        self.origins.insert(key.into(), rect);
    }

    /// Records the destination bounds for a keyed shared element.
    pub fn record_target(&mut self, key: impl Into<String>, rect: Rect) {
        self.targets.insert(key.into(), rect);
    }

    /// Interpolates the geometry for `key` between its recorded origin and target at normalized
    /// progress `t` in `[0.0, 1.0]` eased by `curve`. Returns `None` if either endpoint is missing.
    #[must_use]
    pub fn interpolated_rect(&self, key: &str, t: f32, curve: CubicBezier) -> Option<Rect> {
        let origin = self.origins.get(key)?;
        let target = self.targets.get(key)?;
        let clamped_t = sanitize_progress(t);
        let eased = curve.sample(clamped_t);
        Some(Rect::new(
            origin.x.lerp(target.x, eased),
            origin.y.lerp(target.y, eased),
            origin.width.lerp(target.width, eased).max(0.0),
            origin.height.lerp(target.height, eased).max(0.0),
        ))
    }

    /// Variant of [`Self::interpolated_rect`] that snaps to the target rect when reduced motion
    /// is active.
    #[must_use]
    pub fn interpolated_rect_with_policy(
        &self,
        key: &str,
        t: f32,
        curve: CubicBezier,
        policy: ReducedMotionPolicy,
        os_reduced_motion: bool,
    ) -> Option<Rect> {
        let effective_t = effective_progress(t, policy, os_reduced_motion);
        self.interpolated_rect(key, effective_t, curve)
    }

    /// Removes recorded origin and target bounds for `key`.
    pub fn remove(&mut self, key: &str) {
        self.origins.remove(key);
        self.targets.remove(key);
    }

    /// Clears all recorded shared-element bounds.
    pub fn clear(&mut self) {
        self.origins.clear();
        self.targets.clear();
    }
}

#[inline]
fn sanitize_finite(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

#[inline]
fn sanitize_non_negative(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_progress(progress: f32) -> f32 {
    if progress.is_nan() {
        0.0
    } else {
        progress.clamp(0.0, 1.0)
    }
}

#[inline]
fn effective_progress(
    progress: f32,
    policy: ReducedMotionPolicy,
    os_reduced_motion: bool,
) -> f32 {
    if policy.should_snap(os_reduced_motion) {
        1.0
    } else {
        sanitize_progress(progress)
    }
}

#[inline]
fn normalized_time(elapsed_secs: f32, duration_secs: f32) -> f32 {
    if elapsed_secs.is_nan() {
        return 0.0;
    }
    if !duration_secs.is_finite() || duration_secs <= 0.0 {
        return 1.0;
    }
    (elapsed_secs / duration_secs).clamp(0.0, 1.0)
}

#[inline]
fn enter_frame(enter: EnterTransition, eased: f32) -> (f32, f32, f32) {
    let alpha = if enter.fade { eased.clamp(0.0, 1.0) } else { 1.0 };
    let remaining = 1.0 - eased;
    let ox = sanitize_finite(enter.slide_x) * remaining;
    let oy = sanitize_finite(enter.slide_y) * remaining;
    (alpha, ox, oy)
}

#[inline]
fn exit_frame(exit: ExitTransition, eased: f32) -> (f32, f32, f32) {
    let alpha = if exit.fade {
        (1.0 - eased).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let ox = sanitize_finite(exit.slide_x) * eased;
    let oy = sanitize_finite(exit.slide_y) * eased;
    (alpha, ox, oy)
}

/// Converts signed `(offset_x, offset_y)` into `[top, right, bottom, left]` padding edges.
#[inline]
fn slide_padding_edges(offset_x: f32, offset_y: f32) -> [f32; 4] {
    let (top, bottom) = if offset_y >= 0.0 {
        (offset_y, 0.0)
    } else {
        (0.0, -offset_y)
    };
    let (left, right) = if offset_x >= 0.0 {
        (offset_x, 0.0)
    } else {
        (0.0, -offset_x)
    };
    [top, right, bottom, left]
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
