//! Interactive numeric & color input widgets inspired by `egui`:
//! [`DragValue`], [`RangeSlider`], and [`ColorPicker`].

use crate::view::{View, ViewId, ViewModifier, ViewNode};
use serde::{Deserialize, Serialize};

/// Scrubbable numeric input (drag horizontally to adjust, double-click to edit exact value).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DragValue {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub speed: f64,
    pub suffix: Option<String>,
    pub modifiers: ViewModifier,
}

impl DragValue {
    #[must_use]
    pub fn new(value: f64) -> Self {
        Self {
            value,
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
            step: 0.0,
            speed: 0.1,
            suffix: None,
            modifiers: ViewModifier::default(),
        }
    }

    #[must_use]
    pub fn range(mut self, min: f64, max: f64) -> Self {
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        self.min = lo;
        self.max = hi;
        self.value = self.clamp_and_snap(self.value);
        self
    }

    #[must_use]
    pub fn speed(mut self, speed: f64) -> Self {
        self.speed = speed.max(0.0001);
        self
    }

    #[must_use]
    pub fn step(mut self, step: f64) -> Self {
        self.step = step.max(0.0);
        self
    }

    #[must_use]
    pub fn suffix(mut self, suffix: impl Into<String>) -> Self {
        self.suffix = Some(suffix.into());
        self
    }

    /// Applies a horizontal pointer drag delta in logical pixels and returns the clamped value.
    #[must_use]
    pub fn apply_drag(&self, delta_px: f64) -> f64 {
        self.clamp_and_snap(self.value + delta_px * self.speed)
    }

    /// Clamps `v` into `[min, max]` and snaps to `step` when `step > 0`.
    #[must_use]
    pub fn clamp_and_snap(&self, v: f64) -> f64 {
        let clamped = if v.is_finite() {
            v.clamp(self.min, self.max)
        } else {
            self.value.clamp(self.min, self.max)
        };
        if self.step > 0.0 {
            let snapped = (clamped / self.step).round() * self.step;
            snapped.clamp(self.min, self.max)
        } else {
            clamped
        }
    }

    /// Formats the displayed value including optional suffix.
    #[must_use]
    pub fn display_text(&self) -> String {
        match self.suffix {
            Some(ref s) => format!("{:.2}{s}", self.value),
            None => format!("{:.2}", self.value),
        }
    }
    /// Decodes `(value, min, max, speed, suffix)` from [`ViewNode::label`].
    #[must_use]
    pub fn decode_label(raw: &str) -> (f64, f64, f64, f64, &str) {
        let mut parts = raw.split('\x1f');
        if let (Some(v), Some(mn), Some(mx), Some(sp), Some(suf)) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) {
            if let (Ok(v), Ok(mn), Ok(mx), Ok(sp)) = (
                v.parse::<f64>(),
                mn.parse::<f64>(),
                mx.parse::<f64>(),
                sp.parse::<f64>(),
            ) {
                let sp = if sp.is_finite() && sp > 0.0 { sp } else { 1.0 };
                return (v.clamp(mn, mx), mn, mx, sp, suf);
            }
        }
        let v = raw.parse::<f64>().unwrap_or(0.0);
        (v, f64::NEG_INFINITY, f64::INFINITY, 1.0, "")
    }
}

impl View for DragValue {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let suffix = self.suffix.as_deref().unwrap_or("");
        ViewNode {
            id,
            kind: "DragValue".into(),
            label: Some(
                format!(
                    "{}\x1f{}\x1f{}\x1f{}\x1f{suffix}",
                    self.value, self.min, self.max, self.speed
                )
                .into(),
            ),
            spacing: 0.0,
            modifiers: self.modifiers,
            children: Vec::new(),
        }
    }
}

/// Dual-thumb min/max range slider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RangeSlider {
    pub low: f32,
    pub high: f32,
    pub min: f32,
    pub max: f32,
    pub modifiers: ViewModifier,
}

impl RangeSlider {
    #[must_use]
    pub fn new(low: f32, high: f32, min: f32, max: f32) -> Self {
        let (rmin, rmax) = if min <= max { (min, max) } else { (max, min) };
        let lo = low.clamp(rmin, rmax);
        let hi = high.clamp(lo, rmax);
        Self {
            low: lo,
            high: hi,
            min: rmin,
            max: rmax,
            modifiers: ViewModifier::default(),
        }
    }

    /// Sets the lower thumb, clamped to `[min, high]`.
    pub fn set_low(&mut self, value: f32) {
        self.low = value.clamp(self.min, self.high);
    }

    /// Sets the upper thumb, clamped to `[low, max]`.
    pub fn set_high(&mut self, value: f32) {
        self.high = value.clamp(self.low, self.max);
    }

    /// Returns normalized `(low_frac, high_frac)` in `0.0..=1.0`.
    #[must_use]
    pub fn fractions(&self) -> (f32, f32) {
        let span = (self.max - self.min).max(1e-6);
        ((self.low - self.min) / span, (self.high - self.min) / span)
    }
    /// Decodes normalized `(low_frac, high_frac)` from [`ViewNode::label`].
    #[must_use]
    pub fn decode_fractions(raw: &str) -> (f32, f32) {
        if let Some((a, b)) = raw.split_once("..") {
            if let (Ok(lo), Ok(hi)) = (a.parse::<f32>(), b.parse::<f32>()) {
                let lo = lo.clamp(0.0, 1.0);
                let hi = hi.clamp(lo, 1.0);
                return (lo, hi);
            }
        }
        (0.0, 1.0)
    }
}

impl View for RangeSlider {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let (lo, hi) = self.fractions();
        ViewNode {
            id,
            kind: "RangeSlider".into(),
            label: Some(format!("{:.4}..{:.4}", lo.clamp(0.0, 1.0), hi.clamp(0.0, 1.0)).into()),
            spacing: 0.0,
            modifiers: self.modifiers,
            children: Vec::new(),
        }
    }
}

/// Interactive HSVA / RGBA / hex color picker state model.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColorPicker {
    /// Hue in degrees (`0.0..=360.0`).
    pub hue: f32,
    /// Saturation (`0.0..=1.0`).
    pub sat: f32,
    /// Value / brightness (`0.0..=1.0`).
    pub val: f32,
    /// Alpha (`0.0..=1.0`).
    pub alpha: f32,
}

impl Default for ColorPicker {
    fn default() -> Self {
        Self {
            hue: 215.0,
            sat: 0.81,
            val: 0.96,
            alpha: 1.0,
        }
    }
}

impl ColorPicker {
    #[must_use]
    pub fn new(hue: f32, sat: f32, val: f32, alpha: f32) -> Self {
        Self {
            hue: hue.rem_euclid(360.0),
            sat: sat.clamp(0.0, 1.0),
            val: val.clamp(0.0, 1.0),
            alpha: alpha.clamp(0.0, 1.0),
        }
    }

    /// Converts current HSVA color into `[r, g, b, a]` in `0.0..=1.0`.
    #[must_use]
    pub fn to_rgba(&self) -> [f32; 4] {
        let c = self.val * self.sat;
        let x = c * (1.0 - (((self.hue / 60.0) % 2.0) - 1.0).abs());
        let m = self.val - c;
        let (r, g, b) = match (self.hue / 60.0).floor() as i32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        [r + m, g + m, b + m, self.alpha]
    }

    /// Formats the current color as `#RRGGBB` or `#RRGGBBAA` when translucent.
    #[must_use]
    pub fn to_hex(&self) -> String {
        let [r, g, b, a] = self.to_rgba();
        let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        if (a - 1.0).abs() < 1e-3 {
            format!("#{:02X}{:02X}{:02X}", to_u8(r), to_u8(g), to_u8(b))
        } else {
            format!(
                "#{:02X}{:02X}{:02X}{:02X}",
                to_u8(r),
                to_u8(g),
                to_u8(b),
                to_u8(a)
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_value_clamps_snaps_and_formats_suffix() {
        let dv = DragValue::new(10.0)
            .range(0.0, 100.0)
            .speed(0.5)
            .step(2.5)
            .suffix("px");
        assert!((dv.apply_drag(10.0) - 15.0).abs() < 1e-6);
        assert!((dv.apply_drag(500.0) - 100.0).abs() < 1e-6);
        assert!((dv.apply_drag(-500.0) - 0.0).abs() < 1e-6);
        assert_eq!(dv.display_text(), "10.00px");
    }

    #[test]
    fn range_slider_keeps_thumbs_ordered_and_normalized() {
        let mut rs = RangeSlider::new(20.0, 80.0, 0.0, 100.0);
        rs.set_low(95.0);
        assert!((rs.low - 80.0).abs() < 1e-5);
        rs.set_high(10.0);
        assert!((rs.high - 80.0).abs() < 1e-5);
        assert_eq!(rs.fractions(), (0.8, 0.8));
    }

    #[test]
    fn color_picker_converts_hsv_to_rgba_and_hex() {
        assert_eq!(ColorPicker::new(0.0, 1.0, 1.0, 1.0).to_hex(), "#FF0000");
        assert_eq!(ColorPicker::new(120.0, 1.0, 1.0, 1.0).to_hex(), "#00FF00");
        assert_eq!(ColorPicker::new(240.0, 1.0, 1.0, 0.5).to_hex(), "#0000FF80");
    }
}
