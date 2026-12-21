use serde::{Deserialize, Serialize};

/// Maximum fixed physics substep duration (240 Hz) for deterministic integration.
const MAX_SUBSTEP_DT: f32 = 1.0 / 240.0;

/// Hard upper bound on substeps per `step` call to prevent pathological stalls.
const MAX_SUBSTEPS: usize = 10_000;

/// Configuration for a unit-mass damped harmonic oscillator spring.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpringSpec {
    /// Spring stiffness coefficient (`k > 0`). Higher values snap faster.
    pub stiffness: f32,
    /// Damping ratio (`zeta >= 0`). `1.0` is critically damped, `< 1.0` bounces, `> 1.0` is overdamped.
    pub damping_ratio: f32,
    /// Threshold below which displacement and velocity are considered settled.
    pub visibility_threshold: f32,
}

impl SpringSpec {
    /// Playful, underdamped spring with noticeable overshoot.
    pub const BOUNCY: Self = Self::new(200.0, 0.5, 0.001);

    /// Critically damped smooth spring with no overshoot.
    pub const SMOOTH: Self = Self::new(180.0, 1.0, 0.001);

    /// Responsive spring with subtle overshoot for interactive controls.
    pub const SNAPPY: Self = Self::new(400.0, 0.85, 0.001);

    /// High-stiffness critically damped spring for tight, immediate transitions.
    pub const STIFF: Self = Self::new(800.0, 1.0, 0.001);

    /// Creates a new spring specification.
    #[inline]
    pub const fn new(stiffness: f32, damping_ratio: f32, visibility_threshold: f32) -> Self {
        Self {
            stiffness,
            damping_ratio,
            visibility_threshold,
        }
    }

    /// Computes the viscous damping coefficient `c = 2 * zeta * sqrt(k)` for unit mass.
    #[inline]
    pub fn damping_coefficient(self) -> f32 {
        let k = self.stiffness.max(0.0);
        let zeta = self.damping_ratio.max(0.0);
        2.0 * zeta * k.sqrt()
    }

    #[inline]
    fn sanitized_threshold(self) -> f32 {
        if self.visibility_threshold.is_finite() && self.visibility_threshold >= 0.0 {
            self.visibility_threshold
        } else {
            0.001
        }
    }
}

impl Default for SpringSpec {
    #[inline]
    fn default() -> Self {
        Self::SMOOTH
    }
}

/// Mutable state of a 1D damped harmonic oscillator spring.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpringState {
    /// Current position value.
    pub value: f32,
    /// Current velocity in units per second.
    pub velocity: f32,
    /// Destination value the spring converges toward.
    pub target: f32,
}

impl SpringState {
    /// Creates a spring starting at rest at `initial`.
    #[inline]
    pub const fn new(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
        }
    }

    /// Creates a spring at rest at `value`.
    #[inline]
    pub const fn at_rest(value: f32) -> Self {
        Self::new(value)
    }

    /// Creates a spring starting at `value` with zero velocity moving toward `target`.
    #[inline]
    pub const fn with_target(value: f32, target: f32) -> Self {
        Self {
            value,
            velocity: 0.0,
            target,
        }
    }

    /// Updates the target without discarding current position or velocity.
    #[inline]
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Immediately jumps to `value`, sets `target = value`, and zeroes velocity.
    #[inline]
    pub fn snap_to(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    /// Returns `true` when both remaining displacement and velocity are within `spec.visibility_threshold`.
    #[inline]
    pub fn is_settled(&self, spec: SpringSpec) -> bool {
        if !self.value.is_finite() || !self.velocity.is_finite() || !self.target.is_finite() {
            return true;
        }
        let threshold = spec.sanitized_threshold();
        (self.value - self.target).abs() <= threshold && self.velocity.abs() <= threshold
    }

    /// Advances the spring by `dt` seconds using deterministic fixed-size RK4 sub-stepping.
    ///
    /// Returns `true` if the spring is still active after stepping, or `false` if settled.
    /// When the spring settles, `value` is snapped exactly to `target` and `velocity` is zeroed.
    pub fn step(&mut self, spec: SpringSpec, dt: f32) -> bool {
        if !self.value.is_finite()
            || !self.velocity.is_finite()
            || !self.target.is_finite()
            || !spec.stiffness.is_finite()
            || !spec.damping_ratio.is_finite()
            || spec.stiffness <= 0.0
        {
            let target = if self.target.is_finite() {
                self.target
            } else {
                0.0
            };
            self.snap_to(target);
            return false;
        }

        if self.is_settled(spec) {
            self.snap_to(self.target);
            return false;
        }

        if !dt.is_finite() || dt <= 0.0 {
            return true;
        }

        let k = spec.stiffness;
        let c = spec.damping_coefficient();
        let target = self.target;

        let mut remaining = dt;
        let mut substeps = 0usize;

        while remaining > 0.0 && substeps < MAX_SUBSTEPS {
            let h = remaining.min(MAX_SUBSTEP_DT);
            rk4_step(&mut self.value, &mut self.velocity, target, k, c, h);
            remaining -= h;
            substeps += 1;

            if self.is_settled(spec) {
                self.snap_to(target);
                return false;
            }
        }

        if !self.value.is_finite() || !self.velocity.is_finite() || self.is_settled(spec) {
            self.snap_to(target);
            return false;
        }

        true
    }
}

impl Default for SpringState {
    #[inline]
    fn default() -> Self {
        Self::new(0.0)
    }
}

#[inline]
fn rk4_step(x: &mut f32, v: &mut f32, target: f32, k: f32, c: f32, dt: f32) {
    let x0 = *x;
    let v0 = *v;

    let accel = |pos: f32, vel: f32| -k * (pos - target) - c * vel;

    let k1x = v0;
    let k1v = accel(x0, v0);

    let half_dt = 0.5 * dt;
    let k2x = v0 + half_dt * k1v;
    let k2v = accel(x0 + half_dt * k1x, k2x);

    let k3x = v0 + half_dt * k2v;
    let k3v = accel(x0 + half_dt * k2x, k3x);

    let k4x = v0 + dt * k3v;
    let k4v = accel(x0 + dt * k3x, k4x);

    let sixth = dt / 6.0;
    *x = x0 + sixth * (k1x + 2.0 * k2x + 2.0 * k3x + k4x);
    *v = v0 + sixth * (k1v + 2.0 * k2v + 2.0 * k3v + k4v);
}
