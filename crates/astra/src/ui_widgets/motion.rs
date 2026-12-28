//! Opt-in declarative motion helpers backed by `astra_animation`.

use crate::prelude::*;

/// Easing curve or physics spring backing a [`TransitionSpec`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TransitionTiming {
    /// Time-based cubic-bezier easing curve.
    Bezier(CubicBezier),
    /// Physics-based unit-mass damped harmonic oscillator spring.
    Spring(SpringSpec),
}

/// Declarative transition specification combining duration, delay, timing model,
/// and reduced-motion accessibility policy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionSpec {
    /// Active duration in seconds for [`TransitionTiming::Bezier`] transitions.
    pub duration_secs: f32,
    /// Optional start delay in seconds before the transition begins.
    pub delay_secs: f32,
    /// Easing curve or spring physics driving interpolation.
    pub timing: TransitionTiming,
    /// Accessibility policy governing whether motion snaps immediately.
    pub reduced_motion: ReducedMotionPolicy,
}

impl TransitionSpec {
    /// Creates a cubic-bezier transition with zero delay and [`ReducedMotionPolicy::RespectOs`].
    #[must_use]
    pub const fn bezier(duration_secs: f32, curve: CubicBezier) -> Self {
        Self {
            duration_secs,
            delay_secs: 0.0,
            timing: TransitionTiming::Bezier(curve),
            reduced_motion: ReducedMotionPolicy::RespectOs,
        }
    }

    /// Creates a spring-driven transition with zero delay and [`ReducedMotionPolicy::RespectOs`].
    #[must_use]
    pub const fn spring(spec: SpringSpec) -> Self {
        Self {
            duration_secs: 0.0,
            delay_secs: 0.0,
            timing: TransitionTiming::Spring(spec),
            reduced_motion: ReducedMotionPolicy::RespectOs,
        }
    }

    /// Sets the start delay in seconds.
    #[must_use]
    pub const fn with_delay(mut self, delay_secs: f32) -> Self {
        self.delay_secs = delay_secs;
        self
    }

    /// Sets the [`ReducedMotionPolicy`] applied when evaluating this transition.
    #[must_use]
    pub const fn with_reduced_motion(mut self, policy: ReducedMotionPolicy) -> Self {
        self.reduced_motion = policy;
        self
    }

    /// Evaluates normalized progress (`0.0` at start, `1.0` at target; underdamped springs may
    /// briefly overshoot `1.0`). Snaps immediately to `1.0` when reduced motion is active.
    #[must_use]
    pub fn progress(&self, elapsed_secs: f32, os_reduced_motion: bool) -> f32 {
        if self.reduced_motion.should_snap(os_reduced_motion) {
            return 1.0;
        }
        match self.timing {
            TransitionTiming::Bezier(curve) => {
                progress_tween(elapsed_secs, self.delay_secs, self.duration_secs, curve)
            }
            TransitionTiming::Spring(spec) => {
                let delay = sanitize_non_negative(self.delay_secs);
                if elapsed_secs.is_nan() {
                    return 0.0;
                }
                if !elapsed_secs.is_finite() {
                    return if elapsed_secs.is_sign_positive() {
                        1.0
                    } else {
                        0.0
                    };
                }
                if elapsed_secs <= delay {
                    return 0.0;
                }
                spring_value(elapsed_secs - delay, 0.0, 1.0, spec)
            }
        }
    }

    /// Interpolates between `from` and `to` at `elapsed_secs`, snapping directly to `to`
    /// when reduced motion is active.
    #[must_use]
    pub fn sample(&self, elapsed_secs: f32, from: f32, to: f32, os_reduced_motion: bool) -> f32 {
        if self.reduced_motion.should_snap(os_reduced_motion) {
            return to;
        }
        match self.timing {
            TransitionTiming::Bezier(curve) => {
                let t = progress_tween(elapsed_secs, self.delay_secs, self.duration_secs, curve);
                from + (to - from) * t
            }
            TransitionTiming::Spring(spec) => {
                let delay = sanitize_non_negative(self.delay_secs);
                if elapsed_secs.is_nan() {
                    return from;
                }
                if !elapsed_secs.is_finite() {
                    return if elapsed_secs.is_sign_positive() {
                        to
                    } else {
                        from
                    };
                }
                if elapsed_secs <= delay {
                    return from;
                }
                spring_value(elapsed_secs - delay, from, to, spec)
            }
        }
    }

    /// Returns `true` when the transition has settled at its target state.
    #[must_use]
    pub fn is_settled(&self, elapsed_secs: f32, os_reduced_motion: bool) -> bool {
        if self.reduced_motion.should_snap(os_reduced_motion) {
            return true;
        }
        match self.timing {
            TransitionTiming::Bezier(curve) => {
                if elapsed_secs.is_nan() {
                    return false;
                }
                TweenSpec::with_delay(self.duration_secs, self.delay_secs, curve)
                    .is_finished(elapsed_secs)
            }
            TransitionTiming::Spring(spec) => {
                let delay = sanitize_non_negative(self.delay_secs);
                if elapsed_secs.is_nan() {
                    return false;
                }
                if !elapsed_secs.is_finite() {
                    return elapsed_secs.is_sign_positive();
                }
                if elapsed_secs <= delay {
                    return false;
                }
                evaluate_spring(elapsed_secs - delay, 0.0, 1.0, spec).1
            }
        }
    }
}

impl Default for TransitionSpec {
    fn default() -> Self {
        Self::bezier(0.25, CubicBezier::FAST_OUT_SLOW_IN)
    }
}

/// Evaluates eased tween progress in `[0.0, 1.0]` for `elapsed_secs` after `delay_secs`
/// over `duration_secs` using `curve`.
#[must_use]
pub fn progress_tween(
    elapsed_secs: f32,
    delay_secs: f32,
    duration_secs: f32,
    curve: CubicBezier,
) -> f32 {
    if elapsed_secs.is_nan() {
        return 0.0;
    }
    TweenSpec::with_delay(duration_secs, delay_secs, curve).progress(elapsed_secs)
}

/// Evaluates a 1D unit-mass damped harmonic oscillator spring from `from` to `to` at
/// `elapsed_secs` in O(1) time without requiring a mutable [`AnimationClock`].
///
/// Supports underdamped (`damping_ratio < 1.0`), critically damped (`== 1.0`), and
/// overdamped (`> 1.0`) springs, snapping cleanly to `to` once displacement and velocity
/// fall within `spec.visibility_threshold`.
#[must_use]
pub fn spring_value(elapsed_secs: f32, from: f32, to: f32, spec: SpringSpec) -> f32 {
    evaluate_spring(elapsed_secs, from, to, spec).0
}

/// Computes a smooth periodic opacity pulse oscillating between `min_alpha` and `max_alpha`
/// over `period_secs` (both endpoints clamped to `0.0..=1.0`).
#[must_use]
pub fn pulse_opacity(elapsed_secs: f32, min_alpha: f32, max_alpha: f32, period_secs: f32) -> f32 {
    let a = min_alpha.clamp(0.0, 1.0);
    let b = max_alpha.clamp(0.0, 1.0);
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };

    if !elapsed_secs.is_finite() || !period_secs.is_finite() || period_secs <= 0.0 {
        return hi;
    }

    let phase = (elapsed_secs / period_secs).rem_euclid(1.0);
    let wave = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
    (lo + (hi - lo) * wave).clamp(lo, hi)
}

/// Generates a list of clamped entrance delays (in seconds) for `count` staggered items.
#[must_use]
pub fn stagger_schedule(count: usize, cfg: &StaggerConfig) -> Vec<f32> {
    (0..count).map(|index| cfg.delay_for(index)).collect()
}

/// Computes eased opacity (`0.0..=1.0`) for a staggered mount reveal item.
#[must_use]
pub fn stagger_opacity(
    elapsed_secs: f32,
    index: usize,
    delay_step_secs: f32,
    duration_secs: f32,
) -> f32 {
    let start = (index as f32) * delay_step_secs.max(0.0);
    let dur = duration_secs.max(0.001);
    let t = ((elapsed_secs - start) / dur).clamp(0.0, 1.0);
    CubicBezier::EASE_IN_OUT.sample(t)
}

/// Fades a view in over `duration_secs` after `delay_secs` using `CubicBezier::EASE_IN_OUT`.
pub fn fade_in(view: impl View, elapsed_secs: f32, delay_secs: f32, duration_secs: f32) -> impl View {
    let dur = duration_secs.max(0.001);
    let t = ((elapsed_secs - delay_secs.max(0.0)) / dur).clamp(0.0, 1.0);
    view.opacity(CubicBezier::EASE_IN_OUT.sample(t))
}

/// Slides a view vertically from `offset_y` logical pixels into place while fading in over
/// `duration_secs` after `delay_secs` using `CubicBezier::EASE_IN_OUT`.
pub fn slide_fade_in(
    view: impl View,
    elapsed_secs: f32,
    delay_secs: f32,
    duration_secs: f32,
    offset_y: f32,
) -> impl View {
    let eased = progress_tween(elapsed_secs, delay_secs, duration_secs, CubicBezier::EASE_IN_OUT);
    let remaining = if offset_y.is_finite() {
        offset_y * (1.0 - eased)
    } else {
        0.0
    };
    let (top, bottom) = if remaining >= 0.0 {
        (remaining, 0.0)
    } else {
        (0.0, -remaining)
    };
    view.pad_edges(top, 0.0, bottom, 0.0).opacity(eased)
}

/// Applies a staggered fade-in reveal using an [`StaggerConfig`] from `astra_animation`.
pub fn stagger_reveal(
    view: impl View,
    elapsed_secs: f32,
    index: usize,
    cfg: &StaggerConfig,
) -> impl View {
    let delay = cfg.delay_for(index);
    fade_in(view, elapsed_secs, delay, 0.35)
}

#[inline]
fn sanitize_non_negative(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// Analytical closed-form solver for `x'' + 2*zeta*wn*x' + wn^2*(x - to) = 0`,
/// with `x(0) = from`, `x'(0) = 0`. Returns `(value, settled)`.
fn evaluate_spring(elapsed_secs: f32, from: f32, to: f32, spec: SpringSpec) -> (f32, bool) {
    if !to.is_finite() {
        return (0.0, true);
    }
    if !from.is_finite()
        || !spec.stiffness.is_finite()
        || !spec.damping_ratio.is_finite()
        || spec.stiffness <= 0.0
    {
        return (to, true);
    }
    if elapsed_secs.is_nan() || elapsed_secs <= 0.0 {
        return (from, (from - to).abs() <= sanitized_threshold(spec));
    }
    if !elapsed_secs.is_finite() {
        return (to, true);
    }

    let threshold = sanitized_threshold(spec) as f64;
    let x0 = (from - to) as f64;
    if x0.abs() <= threshold {
        return (to, true);
    }

    let t = elapsed_secs as f64;
    let wn = (spec.stiffness as f64).sqrt();
    let zeta = (spec.damping_ratio as f64).max(0.0);

    let (disp, vel) = if zeta < 1.0 - 1e-6 {
        // Underdamped oscillator.
        let wd = wn * (1.0 - zeta * zeta).sqrt();
        let decay = (-zeta * wn * t).exp();
        let angle = wd * t;
        let (sin_a, cos_a) = angle.sin_cos();
        let disp = x0 * decay * (cos_a + (zeta * wn / wd) * sin_a);
        let vel = -x0 * decay * (wn * wn / wd) * sin_a;
        (disp, vel)
    } else if (zeta - 1.0).abs() <= 1e-6 {
        // Critically damped oscillator.
        let decay = (-wn * t).exp();
        let disp = x0 * decay * (1.0 + wn * t);
        let vel = -x0 * decay * (wn * wn * t);
        (disp, vel)
    } else {
        // Overdamped oscillator.
        let s = (zeta * zeta - 1.0).sqrt();
        let r1 = -wn * (zeta - s);
        let r2 = -wn * (zeta + s);
        let c1 = x0 * (zeta + s) / (2.0 * s);
        let c2 = -x0 * (zeta - s) / (2.0 * s);
        let e1 = (r1 * t).exp();
        let e2 = (r2 * t).exp();
        let disp = c1 * e1 + c2 * e2;
        let vel = c1 * r1 * e1 + c2 * r2 * e2;
        (disp, vel)
    };

    if !disp.is_finite() || !vel.is_finite() || (disp.abs() <= threshold && vel.abs() <= threshold)
    {
        (to, true)
    } else {
        ((to as f64 + disp) as f32, false)
    }
}

#[inline]
fn sanitized_threshold(spec: SpringSpec) -> f32 {
    if spec.visibility_threshold.is_finite() && spec.visibility_threshold >= 0.0 {
        spec.visibility_threshold
    } else {
        0.001
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_tween_respects_delay_duration_and_easing_bounds() {
        let curve = CubicBezier::FAST_OUT_SLOW_IN;
        assert_eq!(progress_tween(-1.0, 0.2, 0.5, curve), 0.0);
        assert_eq!(progress_tween(0.0, 0.2, 0.5, curve), 0.0);
        assert_eq!(progress_tween(0.19, 0.2, 0.5, curve), 0.0);
        assert_eq!(progress_tween(0.7, 0.2, 0.5, curve), 1.0);
        assert_eq!(progress_tween(2.5, 0.2, 0.5, curve), 1.0);
        assert_eq!(progress_tween(f32::NAN, 0.0, 0.5, curve), 0.0);

        let mid = progress_tween(0.45, 0.2, 0.5, CubicBezier::LINEAR);
        assert!((mid - 0.5).abs() < 1e-5);

        let eased_mid = progress_tween(0.45, 0.2, 0.5, curve);
        assert!((0.0..=1.0).contains(&eased_mid));
        assert!(eased_mid > 0.5, "FAST_OUT_SLOW_IN should be > 0.5 at midpoint");
    }

    #[test]
    fn transition_spec_reduced_motion_snaps_instantly() {
        let bezier = TransitionSpec::bezier(0.4, CubicBezier::EASE_IN_OUT)
            .with_delay(0.2)
            .with_reduced_motion(ReducedMotionPolicy::RespectOs);

        // Full motion when OS reduced motion is off.
        assert_eq!(bezier.progress(0.0, false), 0.0);
        assert_eq!(bezier.sample(0.1, 10.0, 50.0, false), 10.0);
        assert!(!bezier.is_settled(0.1, false));

        // Instant settle when OS reduced motion is on.
        assert_eq!(bezier.progress(0.0, true), 1.0);
        assert_eq!(bezier.sample(0.0, 10.0, 50.0, true), 50.0);
        assert!(bezier.is_settled(0.0, true));

        // AlwaysInstant snaps even when OS reduced motion is off.
        let instant = TransitionSpec::spring(SpringSpec::BOUNCY)
            .with_reduced_motion(ReducedMotionPolicy::AlwaysInstant);
        assert_eq!(instant.progress(0.0, false), 1.0);
        assert_eq!(instant.sample(0.0, 0.0, 100.0, false), 100.0);
        assert!(instant.is_settled(0.0, false));

        // AlwaysFull keeps animating even when OS reduced motion is on.
        let full = TransitionSpec::bezier(0.4, CubicBezier::LINEAR)
            .with_reduced_motion(ReducedMotionPolicy::AlwaysFull);
        assert!((full.progress(0.2, true) - 0.5).abs() < 1e-5);
        assert!(!full.is_settled(0.2, true));
    }

    #[test]
    fn spring_value_converges_for_underdamped_critical_and_overdamped() {
        // Underdamped (BOUNCY): overshoots then settles exactly at target.
        assert_eq!(spring_value(0.0, 0.0, 1.0, SpringSpec::BOUNCY), 0.0);
        let mut peak = 0.0_f32;
        for step in 1..=180 {
            let t = step as f32 / 60.0;
            peak = peak.max(spring_value(t, 0.0, 1.0, SpringSpec::BOUNCY));
        }
        assert!(peak > 1.05, "expected bouncy overshoot, got peak {peak}");
        assert_eq!(spring_value(3.0, 0.0, 1.0, SpringSpec::BOUNCY), 1.0);

        // Critically damped (SMOOTH): converges monotonically without overshoot.
        let mut prev = 0.0_f32;
        for step in 1..=180 {
            let t = step as f32 / 60.0;
            let v = spring_value(t, 0.0, 100.0, SpringSpec::SMOOTH);
            assert!(v >= prev - 1e-4, "smooth spring moved backward: {v} < {prev}");
            assert!(v <= 100.001, "smooth spring overshot: {v}");
            prev = v;
        }
        assert_eq!(spring_value(3.0, 0.0, 100.0, SpringSpec::SMOOTH), 100.0);

        // Overdamped: converges smoothly without overshoot.
        let overdamped = SpringSpec::new(200.0, 1.5, 0.001);
        let mid = spring_value(0.25, 0.0, 50.0, overdamped);
        assert!(mid > 0.0 && mid < 50.0);
        assert_eq!(spring_value(5.0, 0.0, 50.0, overdamped), 50.0);
    }

    #[test]
    fn pulse_opacity_stays_within_bounds_and_cycles_smoothly() {
        let min_a = 0.25;
        let max_a = 0.85;
        let period = 2.0;

        assert!((pulse_opacity(0.0, min_a, max_a, period) - min_a).abs() < 1e-5);
        assert!((pulse_opacity(1.0, min_a, max_a, period) - max_a).abs() < 1e-5);
        assert!((pulse_opacity(2.0, min_a, max_a, period) - min_a).abs() < 1e-5);

        for i in 0..=40 {
            let t = i as f32 * 0.1;
            let alpha = pulse_opacity(t, min_a, max_a, period);
            assert!(
                (min_a..=max_a).contains(&alpha),
                "pulse alpha {alpha} out of bounds [{min_a}, {max_a}] at t={t}"
            );
        }
    }

    #[test]
    fn stagger_schedule_respects_step_and_max_delay() {
        let cfg = StaggerConfig::new(0.05, 0.12);
        assert!(stagger_schedule(0, &cfg).is_empty());

        let delays = stagger_schedule(5, &cfg);
        assert_eq!(delays.len(), 5);
        assert!((delays[0] - 0.0).abs() < 1e-6);
        assert!((delays[1] - 0.05).abs() < 1e-6);
        assert!((delays[2] - 0.10).abs() < 1e-6);
        assert!((delays[3] - 0.12).abs() < 1e-6);
        assert!((delays[4] - 0.12).abs() < 1e-6);
    }

    #[test]
    fn slide_fade_in_animates_padding_offset_and_opacity() {
        let mut next_id = 1;
        let start_node = slide_fade_in(Text::new("Hi"), 0.0, 0.0, 0.4, 24.0).into_node(&mut next_id);
        assert_eq!(start_node.modifiers.opacity, Some(0.0));
        assert_eq!(start_node.modifiers.padding_edges, Some([24.0, 0.0, 0.0, 0.0]));

        let mut next_id = 1;
        let end_node = slide_fade_in(Text::new("Hi"), 0.5, 0.0, 0.4, 24.0).into_node(&mut next_id);
        assert_eq!(end_node.modifiers.opacity, Some(1.0));
        assert_eq!(end_node.modifiers.padding_edges, Some([0.0, 0.0, 0.0, 0.0]));
    }
}
