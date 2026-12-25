//! Keyframe animation tracks and timing functions inspired by Vizia's `animation/`.

/// CSS-style timing curve evaluated on normalized progress `t in 0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TimingFunction {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}

impl TimingFunction {
    #[must_use]
    pub fn eval(self, t: f32) -> f32 {
        let x = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => x,
            Self::EaseIn => x * x,
            Self::EaseOut => 1.0 - (1.0 - x) * (1.0 - x),
            Self::EaseInOut => {
                if x < 0.5 {
                    2.0 * x * x
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(2) * 0.5
                }
            }
        }
    }
}

/// Single keyframe stop at normalized offset `at` (`0.0..=1.0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keyframe {
    pub at: f32,
    pub value: f32,
    pub timing: TimingFunction,
}

/// Multi-stop keyframe track interpolating smoothly between sorted stops.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimationTrack {
    stops: Vec<Keyframe>,
}

impl AnimationTrack {
    #[must_use]
    pub fn new(mut stops: Vec<Keyframe>) -> Self {
        stops.sort_by(|a, b| a.at.total_cmp(&b.at));
        Self { stops }
    }

    /// Evaluates the interpolated value at normalized time `t in 0.0..=1.0`.
    #[must_use]
    pub fn sample(&self, t: f32) -> f32 {
        let Some(first) = self.stops.first() else {
            return 0.0;
        };
        let x = t.clamp(0.0, 1.0);
        if x <= first.at {
            return first.value;
        }
        for pair in self.stops.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if x <= b.at {
                let span = (b.at - a.at).max(1e-6);
                let local_t = a.timing.eval((x - a.at) / span);
                return a.value + (b.value - a.value) * local_t;
            }
        }
        self.stops.last().map_or(0.0, |s| s.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_track_interpolates_multi_stop_keyframes() {
        let track = AnimationTrack::new(vec![
            Keyframe {
                at: 0.0,
                value: 0.0,
                timing: TimingFunction::Linear,
            },
            Keyframe {
                at: 0.5,
                value: 100.0,
                timing: TimingFunction::EaseOut,
            },
            Keyframe {
                at: 1.0,
                value: 50.0,
                timing: TimingFunction::Linear,
            },
        ]);
        assert!((track.sample(0.0) - 0.0).abs() < 1e-4);
        assert!((track.sample(0.25) - 50.0).abs() < 1e-4);
        assert!((track.sample(0.5) - 100.0).abs() < 1e-4);
        assert!((track.sample(1.0) - 50.0).abs() < 1e-4);
        // EaseOut moves faster early than Linear.
        assert!(TimingFunction::EaseOut.eval(0.5) > 0.5);
        assert!(TimingFunction::EaseIn.eval(0.5) < 0.5);
    }
}
