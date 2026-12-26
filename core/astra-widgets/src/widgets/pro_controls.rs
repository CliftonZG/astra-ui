//! Pro/creative UI controls inspired by Vizia:
//! [`Knob`], [`XYPad`], [`Spinbox`], [`Rating`], and [`Avatar`].

use crate::view::{View, ViewId, ViewModifier, ViewNode};
use serde::{Deserialize, Serialize};

/// Rotary dial control normalized within `[min, max]` with drag sensitivity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Knob {
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub default_value: f32,
    pub modifiers: ViewModifier,
}

impl Knob {
    #[must_use]
    pub fn new(value: f32, min: f32, max: f32) -> Self {
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        let v = value.clamp(lo, hi);
        Self {
            value: v,
            min: lo,
            max: hi,
            default_value: v,
            modifiers: ViewModifier::default(),
        }
    }

    #[must_use]
    pub fn normalized(&self) -> f32 {
        (self.value - self.min) / (self.max - self.min).max(1e-6)
    }

    /// Adjusts value from vertical pointer drag (`delta_y < 0` turns clockwise/up).
    pub fn apply_drag(&mut self, delta_y: f32, sensitivity: f32) {
        let span = self.max - self.min;
        self.value =
            (self.value - delta_y * sensitivity.max(0.0001) * span).clamp(self.min, self.max);
    }

    pub fn reset(&mut self) {
        self.value = self.default_value;
    }
}

impl View for Knob {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        ViewNode {
            id,
            kind: "Knob".into(),
            label: Some(format!("{:.4}", self.normalized()).into()),
            spacing: 0.0,
            modifiers: self.modifiers,
            children: Vec::new(),
        }
    }
}

/// 2D normalized X/Y control pad (`0.0..=1.0` per axis).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct XYPad {
    pub x: f32,
    pub y: f32,
}

impl XYPad {
    #[must_use]
    pub fn new(x: f32, y: f32) -> Self {
        Self {
            x: x.clamp(0.0, 1.0),
            y: y.clamp(0.0, 1.0),
        }
    }

    pub fn set(&mut self, x: f32, y: f32) {
        self.x = x.clamp(0.0, 1.0);
        self.y = y.clamp(0.0, 1.0);
    }
}

/// Numeric stepper with `-` / `+` increment buttons.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spinbox {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub modifiers: ViewModifier,
}

impl Spinbox {
    #[must_use]
    pub fn new(value: f64, min: f64, max: f64, step: f64) -> Self {
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        Self {
            value: value.clamp(lo, hi),
            min: lo,
            max: hi,
            step: step.max(1e-6),
            modifiers: ViewModifier::default(),
        }
    }

    pub fn increment(&mut self) {
        self.value = (self.value + self.step).clamp(self.min, self.max);
    }

    pub fn decrement(&mut self) {
        self.value = (self.value - self.step).clamp(self.min, self.max);
    }
    /// Decodes `(value, min, max, step)` from [`ViewNode::label`].
    #[must_use]
    pub fn decode_label(raw: &str) -> (f64, f64, f64, f64) {
        let mut parts = raw.split('\x1f');
        if let (Some(v), Some(mn), Some(mx), Some(st)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        {
            if let (Ok(v), Ok(mn), Ok(mx), Ok(st)) = (
                v.parse::<f64>(),
                mn.parse::<f64>(),
                mx.parse::<f64>(),
                st.parse::<f64>(),
            ) {
                let st = if st.is_finite() && st > 0.0 { st } else { 1.0 };
                return (v.clamp(mn, mx), mn, mx, st);
            }
        }
        let v = raw.parse::<f64>().unwrap_or(0.0);
        (v, f64::NEG_INFINITY, f64::INFINITY, 1.0)
    }

    /// Formats a spinbox numeric value without trailing `.00` noise for integers.
    #[must_use]
    pub fn format_value(v: f64) -> String {
        if (v - v.round()).abs() < 1e-6 {
            format!("{:.0}", v.round())
        } else {
            format!("{v:.2}")
        }
    }
}

impl View for Spinbox {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        ViewNode {
            id,
            kind: "Spinbox".into(),
            label: Some(format!("{}\x1f{}\x1f{}\x1f{}", self.value, self.min, self.max, self.step).into()),
            spacing: 0.0,
            modifiers: self.modifiers,
            children: Vec::new(),
        }
    }
}

/// Star/step rating control (`0..=max_stars`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rating {
    pub value: u8,
    pub max_stars: u8,
}

impl Rating {
    #[must_use]
    pub fn new(value: u8, max_stars: u8) -> Self {
        let max = max_stars.max(1);
        Self {
            value: value.min(max),
            max_stars: max,
        }
    }

    pub fn set(&mut self, value: u8) {
        self.value = value.min(self.max_stars);
    }
}

/// User avatar badge with computed initials and optional presence status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Avatar {
    pub name: String,
    pub online: Option<bool>,
}

impl Avatar {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            online: None,
        }
    }

    #[must_use]
    pub fn initials(&self) -> String {
        self.name
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pro_controls_clamp_step_and_compute_initials() {
        let mut knob = Knob::new(50.0, 0.0, 100.0);
        knob.apply_drag(-20.0, 0.01);
        assert!((knob.value - 70.0).abs() < 1e-4);
        assert!((knob.normalized() - 0.7).abs() < 1e-4);
        knob.reset();
        assert!((knob.value - 50.0).abs() < 1e-4);

        let mut pad = XYPad::new(0.2, 0.8);
        pad.set(1.5, -0.3);
        assert_eq!((pad.x, pad.y), (1.0, 0.0));

        let mut sb = Spinbox::new(9.0, 0.0, 10.0, 2.0);
        sb.increment();
        assert!((sb.value - 10.0).abs() < 1e-6);
        sb.decrement();
        assert!((sb.value - 8.0).abs() < 1e-6);

        let mut r = Rating::new(3, 5);
        r.set(9);
        assert_eq!(r.value, 5);
        assert_eq!(Avatar::new("Ada Lovelace").initials(), "AL");
    }
}
