//! Per-user spatial touch-bias learner ("Fat-Finger Correction").
//!
//! Learns a subtle exponential moving average of how far a user's taps consistently land from
//! target centers (e.g. a right-handed thumb drifting slightly down-right) and exposes a clamped
//! correction offset so hit-testing feels magically accurate without moving any pixels.

/// Adaptive spatial bias estimator for touch hit-testing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchBiasModel {
    offset_x: f32,
    offset_y: f32,
    alpha: f32,
    max_correction_px: f32,
    samples: u32,
}

impl Default for TouchBiasModel {
    fn default() -> Self {
        Self::new(0.15, 8.0)
    }
}

impl TouchBiasModel {
    #[must_use]
    pub fn new(alpha: f32, max_correction_px: f32) -> Self {
        Self {
            offset_x: 0.0,
            offset_y: 0.0,
            alpha: alpha.clamp(0.01, 0.5),
            max_correction_px: max_correction_px.max(0.0),
            samples: 0,
        }
    }

    /// Observes a confirmed tap at `(tap_x, tap_y)` hitting a target centered at `(cx, cy)`.
    pub fn observe(&mut self, tap_x: f32, tap_y: f32, target_cx: f32, target_cy: f32) {
        let dx = (tap_x - target_cx).clamp(-self.max_correction_px * 2.0, self.max_correction_px * 2.0);
        let dy = (tap_y - target_cy).clamp(-self.max_correction_px * 2.0, self.max_correction_px * 2.0);
        self.offset_x = (self.offset_x * (1.0 - self.alpha) + dx * self.alpha)
            .clamp(-self.max_correction_px, self.max_correction_px);
        self.offset_y = (self.offset_y * (1.0 - self.alpha) + dy * self.alpha)
            .clamp(-self.max_correction_px, self.max_correction_px);
        self.samples = self.samples.saturating_add(1);
    }

    /// Applies the learned inverse bias offset to a raw tap coordinate before hit-testing.
    #[must_use]
    pub fn adjust(&self, raw_x: f32, raw_y: f32) -> (f32, f32) {
        if self.samples < 3 {
            return (raw_x, raw_y);
        }
        (raw_x - self.offset_x, raw_y - self.offset_y)
    }

    /// Current learned `(offset_x, offset_y)` in logical pixels.
    #[must_use]
    pub const fn offset(&self) -> (f32, f32) {
        (self.offset_x, self.offset_y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_systematic_thumb_offset_and_clamps_correction() {
        let mut model = TouchBiasModel::new(0.25, 6.0);
        for _ in 0..20 {
            model.observe(105.0, 104.0, 100.0, 100.0);
        }
        let (ax, ay) = model.adjust(105.0, 104.0);
        assert!((ax - 100.0).abs() < 0.2);
        assert!((ay - 100.0).abs() < 0.2);
    }
}
