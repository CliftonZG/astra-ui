//! Physics springs, cubic bezier easing, tweens, and an idle-aware animation clock.
//!
//! # Example
//!
//! ```
//! use astra_animation::{AnimationClock, SpringSpec};
//!
//! let mut clock = AnimationClock::new();
//! let x = clock.spawn_spring(0.0, SpringSpec::SNAPPY);
//! assert!(!clock.has_active());
//!
//! clock.set_spring_target(x, 100.0);
//! assert!(clock.has_active());
//!
//! for _ in 0..180 {
//!     if !clock.tick(1.0 / 60.0) {
//!         break;
//!     }
//! }
//! assert!(!clock.has_active());
//! assert_eq!(clock.spring_value(x), Some(100.0));
//! ```

mod motion;
pub use motion::{hero, motion_policy, motion_scheme};
pub mod animatable;
pub mod easing;
pub mod projection;
pub mod keyframes;
pub mod movie_clip;
pub use keyframes::{AnimationTrack, TimingFunction};
pub mod spring;
pub mod transitions;

pub use animatable::{Animatable, AnimatedVisibilityState, AnimationClock, AnimationId, Lerp};
pub use easing::{CubicBezier, TweenSpec};
pub use motion_scheme::MotionScheme;
pub use movie_clip::{FrameAction, MovieClip, TrackEasing, TrackKeyframe};
pub use spring::{SpringSpec, SpringState};
pub use transitions::{Keyframe, KeyframeTrack, ReducedMotionPolicy, StaggerConfig};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_presets_have_valid_parameters() {
        for spec in [
            SpringSpec::BOUNCY,
            SpringSpec::SMOOTH,
            SpringSpec::SNAPPY,
            SpringSpec::STIFF,
        ] {
            assert!(spec.stiffness > 0.0);
            assert!(spec.damping_ratio > 0.0);
            assert!(spec.visibility_threshold > 0.0);
            assert!(spec.damping_coefficient() > 0.0);
        }
        const {
            assert!(SpringSpec::BOUNCY.damping_ratio < 1.0);
            assert!(SpringSpec::STIFF.stiffness > SpringSpec::SNAPPY.stiffness);
        }
        assert_eq!(SpringSpec::SMOOTH.damping_ratio, 1.0);
    }

    #[test]
    fn spring_bouncy_overshoots_and_settles() {
        let mut s = SpringState::with_target(0.0, 1.0);
        let mut peak = 0.0_f32;
        for _ in 0..300 {
            let active = s.step(SpringSpec::BOUNCY, 1.0 / 60.0);
            peak = peak.max(s.value);
            if !active {
                break;
            }
        }
        assert!(peak > 1.05, "expected bouncy overshoot, got peak {peak}");
        assert!(s.is_settled(SpringSpec::BOUNCY));
        assert_eq!(s.value, 1.0);
        assert_eq!(s.velocity, 0.0);
    }

    #[test]
    fn spring_smooth_converges_without_overshoot() {
        let mut s = SpringState::with_target(0.0, 100.0);
        let mut max_val = 0.0_f32;
        let mut active = true;
        for _ in 0..240 {
            active = s.step(SpringSpec::SMOOTH, 1.0 / 60.0);
            max_val = max_val.max(s.value);
            if !active {
                break;
            }
        }
        assert!(!active);
        assert!(
            max_val <= 100.001,
            "critically damped spring overshot: {max_val}"
        );
        assert_eq!(s.value, 100.0);
    }

    #[test]
    fn spring_substepping_is_deterministic() {
        let mut a = SpringState::with_target(0.0, 10.0);
        let mut b = SpringState::with_target(0.0, 10.0);

        a.step(SpringSpec::SNAPPY, 1.0 / 30.0);
        b.step(SpringSpec::SNAPPY, 1.0 / 60.0);
        b.step(SpringSpec::SNAPPY, 1.0 / 60.0);

        assert!(
            (a.value - b.value).abs() < 1e-4,
            "expected deterministic substepping, got {} vs {}",
            a.value,
            b.value
        );
    }

    #[test]
    fn cubic_bezier_presets_and_boundaries() {
        for curve in [
            CubicBezier::FAST_OUT_SLOW_IN,
            CubicBezier::LINEAR_OUT_SLOW_IN,
            CubicBezier::FAST_OUT_LINEAR_IN,
            CubicBezier::EASE_IN_OUT,
            CubicBezier::LINEAR,
        ] {
            assert_eq!(curve.sample(-0.5), 0.0);
            assert_eq!(curve.sample(0.0), 0.0);
            assert_eq!(curve.sample(1.0), 1.0);
            assert_eq!(curve.sample(1.5), 1.0);
            let mid = curve.sample(0.5);
            assert!((0.0..=1.0).contains(&mid));
        }

        assert!((CubicBezier::LINEAR.sample(0.37) - 0.37).abs() < 1e-6);
        assert!(
            CubicBezier::FAST_OUT_SLOW_IN.sample(0.25)
                < CubicBezier::LINEAR_OUT_SLOW_IN.sample(0.25)
        );
    }

    #[test]
    fn tween_spec_delay_and_completion() {
        let spec = TweenSpec::with_delay(0.5, 0.2, CubicBezier::LINEAR);
        assert_eq!(spec.total_duration_secs(), 0.7);
        assert_eq!(spec.progress(0.1), 0.0);
        assert!(!spec.is_finished(0.1));
        assert!((spec.progress(0.45) - 0.5).abs() < 1e-5);
        assert_eq!(spec.progress(0.7), 1.0);
        assert!(spec.is_finished(0.7));
        assert!(spec.is_finished(1.0));
    }

    #[test]
    fn lerp_primitives_tuples_and_arrays() {
        assert_eq!(0.0_f32.lerp(10.0, 0.25), 2.5);
        assert_eq!((0.0_f32, 10.0_f32).lerp((10.0, 20.0), 0.5), (5.0, 15.0));
        assert_eq!(
            [0.0_f32, 1.0, 2.0, 3.0].lerp([1.0, 3.0, 6.0, 11.0], 0.5),
            [0.5, 2.0, 4.0, 7.0]
        );
    }

    #[test]
    fn animatable_spring_and_tween_lifecycles() {
        let mut color = Animatable::new([0.0_f32, 0.0, 0.0, 1.0]);
        assert!(!color.is_running());

        color.animate_with_tween(
            [1.0, 0.5, 0.0, 1.0],
            TweenSpec::new(0.2, CubicBezier::LINEAR),
        );
        assert!(color.is_running());
        assert!(color.tick(0.1));
        assert!((color.get()[0] - 0.5).abs() < 1e-5);
        assert!(!color.tick(0.1));
        assert_eq!(color.get(), [1.0, 0.5, 0.0, 1.0]);

        let mut pos = Animatable::new((0.0_f32, 0.0_f32));
        pos.animate_to((50.0, -25.0), SpringSpec::STIFF);
        assert!(pos.is_running());
        for _ in 0..180 {
            if !pos.tick(1.0 / 60.0) {
                break;
            }
        }
        assert!(!pos.is_running());
        assert_eq!(pos.get(), (50.0, -25.0));
    }

    #[test]
    fn animated_visibility_state_transitions() {
        let mut state = AnimatedVisibilityState::Hidden;
        assert!(!state.is_mounted());
        assert!(!state.is_transitioning());
        assert!(!state.is_target_visible());

        state.set_target(true);
        assert_eq!(state, AnimatedVisibilityState::Entering);
        assert!(state.is_mounted());
        assert!(state.is_transitioning());
        assert!(state.is_target_visible());

        state.mark_settled();
        assert_eq!(state, AnimatedVisibilityState::Visible);
        assert!(state.is_mounted());
        assert!(!state.is_transitioning());

        state.set_target(false);
        assert_eq!(state, AnimatedVisibilityState::Exiting);
        assert!(state.is_mounted());
        assert!(state.is_transitioning());
        assert!(!state.is_target_visible());

        state.mark_settled();
        assert_eq!(state, AnimatedVisibilityState::Hidden);
        assert!(!state.is_mounted());
    }

    #[test]
    fn animation_clock_zero_wakeup_when_idle() {
        let mut clock = AnimationClock::new();
        assert!(!clock.has_active());
        assert!(!clock.tick(1.0 / 60.0));
        assert_eq!(clock.elapsed_secs(), 0.0);

        let a = clock.spawn_spring(0.0, SpringSpec::STIFF);
        assert!(!clock.has_active());

        clock.set_spring_target(a, 10.0);
        assert!(clock.has_active());
        assert_eq!(clock.active_count(), 1);

        let mut frames = 0;
        while clock.tick(1.0 / 60.0) {
            frames += 1;
            assert!(frames < 300, "clock failed to settle");
        }
        assert!(!clock.has_active());
        assert_eq!(clock.active_count(), 0);
        assert_eq!(clock.spring_value(a), Some(10.0));

        let settled_time = clock.elapsed_secs();
        assert!(!clock.tick(1.0 / 60.0));
        assert_eq!(clock.elapsed_secs(), settled_time);

        assert!(clock.remove(a));
        assert_eq!(clock.spring_value(a), None);
    }

    #[test]
    fn serde_roundtrip_specs_and_state() {
        let spec = SpringSpec::SNAPPY;
        let json = serde_json::to_string(&spec).unwrap();
        let decoded: SpringSpec = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, spec);

        let tween = TweenSpec::with_delay(0.3, 0.1, CubicBezier::EASE_IN_OUT);
        let json = serde_json::to_string(&tween).unwrap();
        let decoded: TweenSpec = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, tween);
    }
}
