//! Material 3 Expressive motion schemes pairing spatial springs with critically damped effects.

use crate::spring::SpringSpec;

/// Standard vs Expressive physics motion token set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionScheme {
    pub fast_spatial: SpringSpec,
    pub default_spatial: SpringSpec,
    pub slow_spatial: SpringSpec,
    pub fast_effects: SpringSpec,
    pub default_effects: SpringSpec,
    pub slow_effects: SpringSpec,
}

impl MotionScheme {
    /// Material 3 Standard motion scheme — crisp, minimal bounce.
    #[must_use]
    pub const fn standard() -> Self {
        Self {
            fast_spatial: SpringSpec {
                stiffness: 1400.0,
                damping_ratio: 0.9,
                visibility_threshold: 0.001,
            },
            default_spatial: SpringSpec {
                stiffness: 700.0,
                damping_ratio: 0.9,
                visibility_threshold: 0.001,
            },
            slow_spatial: SpringSpec {
                stiffness: 300.0,
                damping_ratio: 0.9,
                visibility_threshold: 0.001,
            },
            fast_effects: SpringSpec {
                stiffness: 3800.0,
                damping_ratio: 1.0,
                visibility_threshold: 0.001,
            },
            default_effects: SpringSpec {
                stiffness: 1600.0,
                damping_ratio: 1.0,
                visibility_threshold: 0.001,
            },
            slow_effects: SpringSpec {
                stiffness: 800.0,
                damping_ratio: 1.0,
                visibility_threshold: 0.001,
            },
        }
    }

    /// Material 3 Expressive motion scheme — lively spatial overshoot, zero-overshoot effects.
    #[must_use]
    pub const fn expressive() -> Self {
        Self {
            fast_spatial: SpringSpec {
                stiffness: 800.0,
                damping_ratio: 0.6,
                visibility_threshold: 0.001,
            },
            default_spatial: SpringSpec {
                stiffness: 380.0,
                damping_ratio: 0.65,
                visibility_threshold: 0.001,
            },
            slow_spatial: SpringSpec {
                stiffness: 200.0,
                damping_ratio: 0.72,
                visibility_threshold: 0.001,
            },
            fast_effects: SpringSpec {
                stiffness: 3200.0,
                damping_ratio: 1.0,
                visibility_threshold: 0.001,
            },
            default_effects: SpringSpec {
                stiffness: 1400.0,
                damping_ratio: 1.0,
                visibility_threshold: 0.001,
            },
            slow_effects: SpringSpec {
                stiffness: 700.0,
                damping_ratio: 1.0,
                visibility_threshold: 0.001,
            },
        }
    }
}

impl Default for MotionScheme {
    fn default() -> Self {
        Self::standard()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spring::SpringState;

    #[test]
    fn expressive_spatial_overshoots_while_effects_does_not() {
        let scheme = MotionScheme::expressive();
        let mut spatial = SpringState::with_target(0.0, 1.0);
        let mut max_spatial = 0.0_f32;
        for _ in 0..180 {
            let active = spatial.step(scheme.default_spatial, 1.0 / 60.0);
            max_spatial = max_spatial.max(spatial.value);
            if !active {
                break;
            }
        }
        assert!(
            max_spatial > 1.05,
            "expected expressive overshoot, got {max_spatial}"
        );

        let mut effects = SpringState::with_target(0.0, 1.0);
        let mut max_effects = 0.0_f32;
        for _ in 0..180 {
            let active = effects.step(scheme.default_effects, 1.0 / 60.0);
            max_effects = max_effects.max(effects.value);
            if !active {
                break;
            }
        }
        assert!(
            max_effects <= 1.001,
            "effects spring must not overshoot, got {max_effects}"
        );
    }
}
