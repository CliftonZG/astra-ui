//! Keyframe interpolation tracks, stagger timing, and reduced-motion accessibility policy.

use crate::animatable::Lerp;
use crate::easing::CubicBezier;
use serde::{Deserialize, Serialize};

/// Single keyframe stop at normalized progress `t` in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Keyframe<T> {
    pub t: f32,
    pub value: T,
}

/// Multi-stop keyframe track interpolated with an optional [`CubicBezier`] easing curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyframeTrack<T> {
    stops: Vec<Keyframe<T>>,
    easing: CubicBezier,
}

impl<T: Lerp + Copy> KeyframeTrack<T> {
    /// Creates a track from keyframe stops, sorting by `t` clamped to `[0.0, 1.0]`.
    #[must_use]
    pub fn new(mut stops: Vec<Keyframe<T>>, easing: CubicBezier) -> Self {
        for stop in &mut stops {
            stop.t = stop.t.clamp(0.0, 1.0);
        }
        stops.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        Self { stops, easing }
    }

    /// Samples the track at normalized progress `t` in `[0.0, 1.0]`.
    #[must_use]
    pub fn sample(&self, t: f32) -> Option<T> {
        let first = self.stops.first()?;
        let last = self.stops.last()?;
        let eased = self.easing.sample(t.clamp(0.0, 1.0));
        if eased <= first.t {
            return Some(first.value);
        }
        if eased >= last.t {
            return Some(last.value);
        }
        for pair in self.stops.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if eased >= a.t && eased <= b.t {
                let span = (b.t - a.t).max(1e-6);
                let local_t = ((eased - a.t) / span).clamp(0.0, 1.0);
                return Some(T::lerp(a.value, b.value, local_t));
            }
        }
        Some(last.value)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.stops.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.stops.is_empty()
    }
}

/// Delay generator for cascading list/grid entrance animations.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StaggerConfig {
    pub step_secs: f32,
    pub max_delay_secs: f32,
}

impl StaggerConfig {
    #[must_use]
    pub const fn new(step_secs: f32, max_delay_secs: f32) -> Self {
        Self {
            step_secs,
            max_delay_secs,
        }
    }

    /// Returns the clamped entrance delay in seconds for item `index`.
    #[must_use]
    pub fn delay_for(&self, index: usize) -> f32 {
        (index as f32 * self.step_secs.max(0.0)).min(self.max_delay_secs.max(0.0))
    }
}

/// Accessibility preference controlling whether motion should animate or snap instantly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ReducedMotionPolicy {
    #[default]
    RespectOs,
    AlwaysFull,
    AlwaysInstant,
}

impl ReducedMotionPolicy {
    /// Returns `true` when animations should complete immediately without interpolation.
    #[must_use]
    pub const fn should_snap(self, os_reduced_motion: bool) -> bool {
        match self {
            Self::RespectOs => os_reduced_motion,
            Self::AlwaysFull => false,
            Self::AlwaysInstant => true,
        }
    }

    /// Scales `duration_secs` to `0.0` when reduced motion is active.
    #[must_use]
    pub const fn effective_duration(self, duration_secs: f32, os_reduced_motion: bool) -> f32 {
        if self.should_snap(os_reduced_motion) {
            0.0
        } else {
            duration_secs
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframe_track_sorts_and_interpolates_stops() {
        let track = KeyframeTrack::new(
            vec![
                Keyframe {
                    t: 1.0,
                    value: 100.0_f32,
                },
                Keyframe { t: 0.0, value: 0.0 },
                Keyframe {
                    t: 0.5,
                    value: 20.0,
                },
            ],
            CubicBezier::LINEAR,
        );
        assert_eq!(track.sample(0.0), Some(0.0));
        assert!((track.sample(0.25).unwrap() - 10.0).abs() < 1e-4);
        assert!((track.sample(0.75).unwrap() - 60.0).abs() < 1e-4);
        assert_eq!(track.sample(1.0), Some(100.0));
    }

    #[test]
    fn stagger_and_reduced_motion_policy_behave_cleanly() {
        let stagger = StaggerConfig::new(0.05, 0.20);
        assert!((stagger.delay_for(2) - 0.10).abs() < 1e-5);
        assert!((stagger.delay_for(10) - 0.20).abs() < 1e-5);

        assert!(ReducedMotionPolicy::RespectOs.should_snap(true));
        assert!(!ReducedMotionPolicy::RespectOs.should_snap(false));
        assert!(!ReducedMotionPolicy::AlwaysFull.should_snap(true));
        assert_eq!(
            ReducedMotionPolicy::AlwaysInstant.effective_duration(0.3, false),
            0.0
        );
    }
}
