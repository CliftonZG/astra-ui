use super::{EnterTransition, ExitTransition};
use astra_animation::{CubicBezier, Lerp, ReducedMotionPolicy, SpringSpec, SpringState};
use astra_render::Rect;
use std::collections::HashMap;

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
pub(super) fn sanitize_finite(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

#[inline]
pub(super) fn sanitize_non_negative(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

#[inline]
pub(super) fn sanitize_progress(progress: f32) -> f32 {
    if progress.is_nan() {
        0.0
    } else {
        progress.clamp(0.0, 1.0)
    }
}

#[inline]
pub(super) fn effective_progress(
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
pub(super) fn normalized_time(elapsed_secs: f32, duration_secs: f32) -> f32 {
    if elapsed_secs.is_nan() {
        return 0.0;
    }
    if !duration_secs.is_finite() || duration_secs <= 0.0 {
        return 1.0;
    }
    (elapsed_secs / duration_secs).clamp(0.0, 1.0)
}

#[inline]
pub(super) fn enter_frame(enter: EnterTransition, eased: f32) -> (f32, f32, f32) {
    let alpha = if enter.fade { eased.clamp(0.0, 1.0) } else { 1.0 };
    let remaining = 1.0 - eased;
    let ox = sanitize_finite(enter.slide_x) * remaining;
    let oy = sanitize_finite(enter.slide_y) * remaining;
    (alpha, ox, oy)
}

#[inline]
pub(super) fn exit_frame(exit: ExitTransition, eased: f32) -> (f32, f32, f32) {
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
pub(super) fn slide_padding_edges(offset_x: f32, offset_y: f32) -> [f32; 4] {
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

