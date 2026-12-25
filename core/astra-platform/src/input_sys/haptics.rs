//! Three-tier cross-platform haptics API:
//! - **Tier 1 (Semantic)**: [`HapticEffect::Semantic`] / [`HapticPort::trigger`] for one-line OS-idiomatic feel.
//! - **Tier 2 (Parametric & Waveforms)**: [`HapticEffect::Pulse`] and [`HapticEffect::Waveform`] with [`HapticCapabilities`].
//! - **Tier 3 (Escape Hatch & Policy)**: [`HapticEffect::Custom`] plus [`HapticPolicy`] intensity/accessibility controls.

use serde::{Deserialize, Serialize};

/// Semantic haptic feedback styles mapped to native OS actuators (Taptic Engine, Android Vibrator).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HapticStyle {
    Light,
    Medium,
    Heavy,
    Selection,
    Success,
    Warning,
    Error,
}

/// One step in a multi-beat parametric haptic waveform.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HapticStep {
    /// Silence before this pulse in milliseconds.
    pub delay_ms: u32,
    /// Active pulse duration in milliseconds.
    pub duration_ms: u32,
    /// Normalized intensity in `[0.0, 1.0]`.
    pub intensity: f32,
    /// Normalized transient sharpness in `[0.0, 1.0]` (used on Core Haptics / advanced actuators).
    pub sharpness: f32,
}

/// Unified 3-tier haptic effect descriptor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum HapticEffect {
    /// Tier 1: OS-idiomatic semantic feedback.
    Semantic(HapticStyle),
    /// Tier 2: Single parametric pulse.
    Pulse {
        duration_ms: u32,
        intensity: f32,
        sharpness: f32,
    },
    /// Tier 2: Multi-step waveform rhythm.
    Waveform(Vec<HapticStep>),
    /// Tier 3: Platform-specific escape hatch (e.g. `.ahap` JSON, Android composition primitives).
    Custom { tag: String, payload: Vec<u8> },
}

/// Runtime hardware capability flags reported by a [`HapticPort`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HapticCapabilities {
    pub supports_haptics: bool,
    pub supports_amplitude: bool,
    pub supports_waveform: bool,
    pub supports_sharpness: bool,
}

/// Global user/app policy controlling haptic playback.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HapticPolicy {
    pub enabled: bool,
    /// Global multiplier clamped to `[0.0, 1.0]`.
    pub intensity_scale: f32,
}

impl Default for HapticPolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            intensity_scale: 1.0,
        }
    }
}

impl HapticPolicy {
    /// Computes the clamped effective intensity after applying `enabled` and `intensity_scale`.
    #[must_use]
    pub fn effective_intensity(&self, raw: f32) -> f32 {
        if !self.enabled || !raw.is_finite() || !self.intensity_scale.is_finite() {
            return 0.0;
        }
        (raw.clamp(0.0, 1.0) * self.intensity_scale.clamp(0.0, 1.0)).clamp(0.0, 1.0)
    }
}

/// Host haptic feedback adapter trait supporting all 3 tiers.
pub trait HapticPort {
    /// Reports hardware capabilities of this platform actuator.
    fn capabilities(&self) -> HapticCapabilities;

    /// Plays a semantic, parametric, waveform, or custom haptic effect.
    fn play(&self, effect: &HapticEffect);

    /// Convenience helper for Tier 1 semantic feedback.
    fn trigger(&self, style: HapticStyle) {
        self.play(&HapticEffect::Semantic(style));
    }
}

/// No-op haptic port for unsupported platforms or headless tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopHapticPort;

impl HapticPort for NoopHapticPort {
    fn capabilities(&self) -> HapticCapabilities {
        HapticCapabilities::default()
    }

    fn play(&self, _effect: &HapticEffect) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_scales_and_disables_cleanly() {
        let on = HapticPolicy {
            enabled: true,
            intensity_scale: 0.5,
        };
        assert!((on.effective_intensity(0.8) - 0.4).abs() < 1e-6);
        assert_eq!(on.effective_intensity(f32::NAN), 0.0);
        let off = HapticPolicy {
            enabled: false,
            intensity_scale: 1.0,
        };
        assert_eq!(off.effective_intensity(1.0), 0.0);
        let clamped = HapticPolicy {
            enabled: true,
            intensity_scale: 2.5,
        };
        assert!((clamped.effective_intensity(1.5) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn noop_port_reports_no_capabilities_and_accepts_all_tiers() {
        let port = NoopHapticPort;
        assert!(!port.capabilities().supports_haptics);
        port.trigger(HapticStyle::Selection);
        port.play(&HapticEffect::Pulse {
            duration_ms: 20,
            intensity: 0.7,
            sharpness: 0.5,
        });
        port.play(&HapticEffect::Waveform(vec![HapticStep {
            delay_ms: 0,
            duration_ms: 15,
            intensity: 0.8,
            sharpness: 0.3,
        }]));
        port.play(&HapticEffect::Custom {
            tag: "ahap".into(),
            payload: vec![1, 2, 3],
        });
    }
}
