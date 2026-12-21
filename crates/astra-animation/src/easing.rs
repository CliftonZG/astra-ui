use serde::{Deserialize, Serialize};

/// Convergence tolerance for solving `bezier_x(t) = x`.
const BEZIER_EPSILON: f32 = 1e-6;
/// Maximum Newton-Raphson iterations before falling back to bisection.
const NEWTON_ITERATIONS: usize = 8;
/// Maximum bisection iterations for guaranteed convergence.
const BISECTION_ITERATIONS: usize = 16;

/// Cubic bezier easing curve with endpoints fixed at `(0, 0)` and `(1, 1)`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CubicBezier {
    /// First control point X coordinate.
    pub x1: f32,
    /// First control point Y coordinate.
    pub y1: f32,
    /// Second control point X coordinate.
    pub x2: f32,
    /// Second control point Y coordinate.
    pub y2: f32,
}

impl CubicBezier {
    /// Fast acceleration, slow deceleration (standard Material curve).
    pub const FAST_OUT_SLOW_IN: Self = Self::new(0.4, 0.0, 0.2, 1.0);

    /// Incoming elements: linear start, slow settle.
    pub const LINEAR_OUT_SLOW_IN: Self = Self::new(0.0, 0.0, 0.2, 1.0);

    /// Outgoing elements: fast exit, linear end.
    pub const FAST_OUT_LINEAR_IN: Self = Self::new(0.4, 0.0, 1.0, 1.0);

    /// Symmetric ease-in-out curve.
    pub const EASE_IN_OUT: Self = Self::new(0.42, 0.0, 0.58, 1.0);

    /// Constant-rate linear interpolation.
    pub const LINEAR: Self = Self::new(0.0, 0.0, 1.0, 1.0);

    /// Creates a new cubic bezier curve with control points `(x1, y1)` and `(x2, y2)`.
    #[inline]
    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }

    /// Evaluates the curve at normalized time `x`, clamped to `[0.0, 1.0]`.
    pub fn sample(self, x: f32) -> f32 {
        if !x.is_finite() || x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        if (self.x1 - self.y1).abs() <= f32::EPSILON && (self.x2 - self.y2).abs() <= f32::EPSILON {
            return x;
        }

        let t = self.solve_parameter(x);
        sample_component(t, self.y1, self.y2)
    }

    fn solve_parameter(self, x: f32) -> f32 {
        let mut lo = 0.0_f32;
        let mut hi = 1.0_f32;
        let mut t = x;

        for _ in 0..NEWTON_ITERATIONS {
            let current_x = sample_component(t, self.x1, self.x2) - x;
            if current_x.abs() <= BEZIER_EPSILON {
                return t;
            }
            if current_x < 0.0 {
                lo = t;
            } else {
                hi = t;
            }

            let slope = sample_derivative(t, self.x1, self.x2);
            if slope.abs() <= BEZIER_EPSILON {
                break;
            }

            let next_t = t - current_x / slope;
            if next_t <= lo || next_t >= hi {
                break;
            }
            t = next_t;
        }

        // Bisection fallback guarantees convergence on flat or extreme tangents.
        let mut mid = 0.5 * (lo + hi);
        for _ in 0..BISECTION_ITERATIONS {
            let err = sample_component(mid, self.x1, self.x2) - x;
            if err.abs() <= BEZIER_EPSILON || (hi - lo) <= BEZIER_EPSILON {
                break;
            }
            if err < 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
            mid = 0.5 * (lo + hi);
        }

        mid
    }
}

impl Default for CubicBezier {
    #[inline]
    fn default() -> Self {
        Self::FAST_OUT_SLOW_IN
    }
}

#[inline]
fn sample_component(t: f32, p1: f32, p2: f32) -> f32 {
    let inv = 1.0 - t;
    3.0 * inv * inv * t * p1 + 3.0 * inv * t * t * p2 + t * t * t
}

#[inline]
fn sample_derivative(t: f32, p1: f32, p2: f32) -> f32 {
    let inv = 1.0 - t;
    3.0 * inv * inv * p1 + 6.0 * inv * t * (p2 - p1) + 3.0 * t * t * (1.0 - p2)
}

/// Time-based tween animation specification.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TweenSpec {
    /// Active animation duration in seconds.
    pub duration_secs: f32,
    /// Optional delay before the tween begins moving, in seconds.
    pub delay_secs: f32,
    /// Easing curve applied to normalized elapsed time.
    pub easing: CubicBezier,
}

impl TweenSpec {
    /// Creates a tween with zero delay.
    #[inline]
    pub const fn new(duration_secs: f32, easing: CubicBezier) -> Self {
        Self {
            duration_secs,
            delay_secs: 0.0,
            easing,
        }
    }

    /// Creates a tween with an explicit start delay.
    #[inline]
    pub const fn with_delay(duration_secs: f32, delay_secs: f32, easing: CubicBezier) -> Self {
        Self {
            duration_secs,
            delay_secs,
            easing,
        }
    }

    /// Returns total wall time (`delay_secs + duration_secs`), clamped to non-negative finite values.
    #[inline]
    pub fn total_duration_secs(self) -> f32 {
        let delay = if self.delay_secs.is_finite() {
            self.delay_secs.max(0.0)
        } else {
            0.0
        };
        let duration = if self.duration_secs.is_finite() {
            self.duration_secs.max(0.0)
        } else {
            0.0
        };
        delay + duration
    }

    /// Evaluates eased progress in `[0.0, 1.0]` for `elapsed_secs`.
    pub fn progress(self, elapsed_secs: f32) -> f32 {
        if !elapsed_secs.is_finite() {
            return if elapsed_secs.is_sign_positive() {
                1.0
            } else {
                0.0
            };
        }

        let delay = if self.delay_secs.is_finite() {
            self.delay_secs.max(0.0)
        } else {
            0.0
        };
        let duration = if self.duration_secs.is_finite() {
            self.duration_secs.max(0.0)
        } else {
            0.0
        };

        if elapsed_secs < delay {
            return 0.0;
        }
        if duration <= 0.0 {
            return 1.0;
        }

        let raw = ((elapsed_secs - delay) / duration).clamp(0.0, 1.0);
        self.easing.sample(raw)
    }

    /// Returns `true` once `elapsed_secs` has reached or passed `delay_secs + duration_secs`.
    #[inline]
    pub fn is_finished(self, elapsed_secs: f32) -> bool {
        if !elapsed_secs.is_finite() {
            return elapsed_secs.is_sign_positive();
        }
        elapsed_secs >= self.total_duration_secs()
    }
}

impl Default for TweenSpec {
    #[inline]
    fn default() -> Self {
        Self::new(0.25, CubicBezier::FAST_OUT_SLOW_IN)
    }
}
