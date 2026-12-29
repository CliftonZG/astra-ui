//! Core 2D geometry and straight-alpha RGBA color primitives.

use serde::{Deserialize, Serialize};

/// Axis-aligned rectangle in logical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Computes the union bounding box of two rectangles.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        let min_x = self.x.min(other.x);
        let min_y = self.y.min(other.y);
        let max_x = (self.x + self.width).max(other.x + other.width);
        let max_y = (self.y + self.height).max(other.y + other.height);
        Self::new(
            min_x,
            min_y,
            (max_x - min_x).max(0.0),
            (max_y - min_y).max(0.0),
        )
    }

    /// Returns `true` if `self` has zero or negative area.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    /// Computes the intersection of two rectangles, returning `None` if disjoint.
    #[must_use]
    pub fn intersect(self, other: Self) -> Option<Self> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.width).min(other.x + other.width);
        let y1 = (self.y + self.height).min(other.y + other.height);
        if x1 > x0 && y1 > y0 {
            Some(Self::new(x0, y0, x1 - x0, y1 - y0))
        } else {
            None
        }
    }

    /// Returns `true` if `self` overlaps `other`.
    #[must_use]
    pub fn intersects(self, other: Self) -> bool {
        self.x < other.x + other.width
            && self.x + self.width > other.x
            && self.y < other.y + other.height
            && self.y + self.height > other.y
    }

    /// Expands `self` outward by `pad` logical pixels on every side.
    #[must_use]
    pub fn inflate(self, pad: f32) -> Self {
        Self::new(
            self.x - pad,
            self.y - pad,
            (self.width + pad * 2.0).max(0.0),
            (self.height + pad * 2.0).max(0.0),
        )
    }

    /// Snaps `x`, `y`, `width`, and `height` to the physical pixel grid for `scale_factor`.
    #[must_use]
    pub fn snap_to_pixel(self, scale_factor: f32) -> Self {
        let scale = crate::PixelScale::new(scale_factor, 1.).factor();
        Self::new(
            (self.x * scale).round() / scale,
            (self.y * scale).round() / scale,
            (self.width * scale).round() / scale,
            (self.height * scale).round() / scale,
        )
    }

    /// Returns a copy of `self` translated by `(dx, dy)` logical pixels.
    #[must_use]
    pub fn translate(self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.width, self.height)
    }
}

/// Logical thickness of a single physical pixel at the effective display scale.
#[must_use]
pub fn hairline_width(scale_factor: f32) -> f32 {
    1.0 / crate::PixelScale::new(scale_factor, 1.).factor()
}

/// Premultiplied-ready RGBA color.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColorRgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl ColorRgba {
    /// Returns a copy of `self` with its alpha channel multiplied by `opacity` (`0.0..=1.0`).
    #[must_use]
    pub fn scale_alpha(self, opacity: f32) -> Self {
        Self {
            a: (self.a * opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0),
            ..self
        }
    }

    /// Perceptually interpolates between `self` and `other` in Oklab space.
    #[must_use]
    pub fn lerp_oklab(self, other: Self, t: f32) -> Self {
        crate::oklab::lerp_oklab(self, other, t)
    }
}

impl From<[f32; 4]> for ColorRgba {
    fn from([r, g, b, a]: [f32; 4]) -> Self {
        Self { r, g, b, a }
    }
}

impl From<[f32; 3]> for ColorRgba {
    fn from([r, g, b]: [f32; 3]) -> Self {
        Self { r, g, b, a: 1.0 }
    }
}

impl From<ColorRgba> for [f32; 4] {
    fn from(c: ColorRgba) -> Self {
        [c.r, c.g, c.b, c.a]
    }
}
