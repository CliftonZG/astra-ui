//! Reusable continuous zoom state model for pinch, scroll, and stepped zooming.

use serde::{Deserialize, Serialize};

/// Anchor strategy controlling which point stays stationary during zoom gestures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ZoomAnchor {
    /// Keep the top/left content origin stationary (editor-classic behavior).
    Origin,
    /// Keep the content coordinate beneath the cursor or pinch midpoint stationary (browser-like).
    #[default]
    FocalPoint,
}

/// Continuous zoom state with configurable bounds, step size, and anchor strategy.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZoomState {
    /// Current zoom scale factor (`1.0` represents 100%).
    pub scale: f32,
    /// Minimum allowed zoom scale factor.
    pub min_scale: f32,
    /// Maximum allowed zoom scale factor.
    pub max_scale: f32,
    /// Scale increment used by [`Self::zoom_in`] and [`Self::zoom_out`].
    pub step: f32,
    /// Anchor strategy applied by [`Self::apply_pinch_anchored`].
    pub anchor: ZoomAnchor,
}

impl Default for ZoomState {
    fn default() -> Self {
        Self {
            scale: 1.0,
            min_scale: 0.6,
            max_scale: 3.0,
            step: 0.1,
            anchor: ZoomAnchor::FocalPoint,
        }
    }
}

impl ZoomState {
    /// Creates a new [`ZoomState`] with sanitized bounds and step size.
    /// Non-finite/non-positive inputs fall back to defaults; inverted bounds are swapped.
    pub fn new(min_scale: f32, max_scale: f32, step: f32) -> Self {
        let a = if min_scale.is_finite() && min_scale > 0.0 {
            min_scale
        } else {
            0.6
        };
        let b = if max_scale.is_finite() && max_scale > 0.0 {
            max_scale
        } else {
            3.0
        };
        let (min_scale, max_scale) = if a <= b { (a, b) } else { (b, a) };
        let step = if step.is_finite() && step > 0.0 {
            step
        } else {
            0.1
        };
        Self {
            scale: 1.0_f32.clamp(min_scale, max_scale),
            min_scale,
            max_scale,
            step,
            anchor: ZoomAnchor::FocalPoint,
        }
    }

    /// Sets the preferred [`ZoomAnchor`] mode.
    #[must_use]
    pub const fn with_anchor(mut self, anchor: ZoomAnchor) -> Self {
        self.anchor = anchor;
        self
    }

    /// Toggles between [`ZoomAnchor::FocalPoint`] and [`ZoomAnchor::Origin`].
    pub fn toggle_anchor(&mut self) -> ZoomAnchor {
        self.anchor = match self.anchor {
            ZoomAnchor::Origin => ZoomAnchor::FocalPoint,
            ZoomAnchor::FocalPoint => ZoomAnchor::Origin,
        };
        self.anchor
    }

    /// Applies an additive pinch delta, clamped to `[min_scale, max_scale]`.
    /// Returns `true` if `scale` changed; non-finite deltas are ignored.
    pub fn apply_pinch_delta(&mut self, delta: f32) -> bool {
        if !delta.is_finite() {
            return false;
        }
        let next = (self.scale + delta).clamp(self.min_scale, self.max_scale);
        if (next - self.scale).abs() <= f32::EPSILON {
            return false;
        }
        self.scale = next;
        true
    }

    /// Applies `delta` and returns the adjusted 1D scroll offset preserving the anchored point.
    /// Returns `None` if `scale` did not change.
    pub fn apply_pinch_anchored(
        &mut self,
        delta: f32,
        focal_pos: f32,
        viewport_origin: f32,
        scroll_offset: f32,
    ) -> Option<f32> {
        let old_scale = self.scale;
        if !self.apply_pinch_delta(delta) {
            return None;
        }
        if self.anchor == ZoomAnchor::Origin {
            return Some(scroll_offset.max(0.0));
        }
        let ratio = self.scale / old_scale;
        let local = (focal_pos - viewport_origin).max(0.0);
        Some(((scroll_offset.max(0.0) + local) * ratio - local).max(0.0))
    }

    /// Applies `delta` and returns the adjusted `(scroll_x, scroll_y)` preserving both axes.
    /// Returns `None` if `scale` did not change.
    pub fn apply_pinch_anchored_2d(
        &mut self,
        delta: f32,
        focal: (f32, f32),
        viewport_origin: (f32, f32),
        scroll: (f32, f32),
    ) -> Option<(f32, f32)> {
        let old_scale = self.scale;
        if !self.apply_pinch_delta(delta) {
            return None;
        }
        if self.anchor == ZoomAnchor::Origin {
            return Some((scroll.0.max(0.0), scroll.1.max(0.0)));
        }
        let ratio = self.scale / old_scale;
        let lx = (focal.0 - viewport_origin.0).max(0.0);
        let ly = (focal.1 - viewport_origin.1).max(0.0);
        Some((
            ((scroll.0.max(0.0) + lx) * ratio - lx).max(0.0),
            ((scroll.1.max(0.0) + ly) * ratio - ly).max(0.0),
        ))
    }

    /// Increases the zoom scale by `step`. Returns `true` if `scale` changed.
    pub fn zoom_in(&mut self) -> bool {
        self.apply_pinch_delta(self.step)
    }

    /// Decreases the zoom scale by `step`. Returns `true` if `scale` changed.
    pub fn zoom_out(&mut self) -> bool {
        self.apply_pinch_delta(-self.step)
    }

    /// Resets `scale` to `1.0` (clamped to bounds). Returns `true` if `scale` changed.
    pub fn reset(&mut self) -> bool {
        let target = 1.0_f32.clamp(self.min_scale, self.max_scale);
        if (target - self.scale).abs() <= f32::EPSILON {
            return false;
        }
        self.scale = target;
        true
    }

    /// Returns the current zoom level as a rounded percentage (e.g. `100` for `1.0`).
    pub fn percent(&self) -> u32 {
        (self.scale * 100.0).round().max(0.0) as u32
    }

    /// Returns `true` when `scale` is effectively at the default (`1.0`, clamped to bounds).
    pub fn is_default(&self) -> bool {
        let target = 1.0_f32.clamp(self.min_scale, self.max_scale);
        (self.scale - target).abs() <= 1e-4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_sanitized_new() {
        let d = ZoomState::default();
        assert_eq!(
            (d.scale, d.min_scale, d.max_scale, d.step),
            (1.0, 0.6, 3.0, 0.1)
        );
        assert_eq!(d.anchor, ZoomAnchor::FocalPoint);
        assert!(d.is_default() && d.percent() == 100);
        let z = ZoomState::new(2.5, 1.5, -1.0);
        assert_eq!(
            (z.min_scale, z.max_scale, z.step, z.scale),
            (1.5, 2.5, 0.1, 1.5)
        );
        assert_eq!(
            ZoomState::new(f32::NAN, f32::INFINITY, f32::NEG_INFINITY),
            d
        );
    }

    #[test]
    fn pinch_delta_clamps_and_rejects_non_finite() {
        let mut z = ZoomState::default();
        assert!(!z.apply_pinch_delta(f32::NAN) && !z.apply_pinch_delta(f32::INFINITY));
        assert!(!z.apply_pinch_delta(f32::NEG_INFINITY) && !z.apply_pinch_delta(0.0));
        assert!(z.apply_pinch_delta(5.0) && z.scale == 3.0 && !z.apply_pinch_delta(0.5));
        assert!(z.apply_pinch_delta(-10.0) && z.scale == 0.6 && !z.apply_pinch_delta(-0.1));
    }

    #[test]
    fn step_zoom_reset_percent_and_is_default() {
        let mut z = ZoomState::default();
        assert!(z.zoom_in() && z.percent() == 110 && !z.is_default());
        assert!(z.zoom_out() && z.percent() == 100 && z.is_default() && !z.reset());
        z.apply_pinch_delta(0.45);
        assert_eq!(z.percent(), 145);
        assert!(z.reset() && z.is_default() && z.scale == 1.0);
    }

    #[test]
    fn anchored_zoom_preserves_focal_coordinate_and_origin_mode() {
        let mut z = ZoomState::default();
        let before_content_y = (100.0 + (250.0 - 50.0)) / 1.0;
        let next_scroll = z.apply_pinch_anchored(1.0, 250.0, 50.0, 100.0).unwrap();
        let after_content_y = (next_scroll + (250.0 - 50.0)) / z.scale;
        assert!((before_content_y - after_content_y).abs() < 1e-4);

        let mut origin_z = ZoomState::default().with_anchor(ZoomAnchor::Origin);
        assert_eq!(
            origin_z.apply_pinch_anchored(0.5, 250.0, 50.0, 120.0),
            Some(120.0)
        );
        assert_eq!(origin_z.toggle_anchor(), ZoomAnchor::FocalPoint);

        let mut z2 = ZoomState::default();
        let (sx, sy) = z2
            .apply_pinch_anchored_2d(0.5, (200.0, 300.0), (100.0, 100.0), (40.0, 80.0))
            .unwrap();
        assert!(((sx + 100.0) / z2.scale - 140.0).abs() < 1e-4);
        assert!(((sy + 200.0) / z2.scale - 280.0).abs() < 1e-4);
    }
}
