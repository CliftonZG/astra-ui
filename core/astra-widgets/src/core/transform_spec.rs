#![forbid(unsafe_code)]
//! CSS-inspired positioning modes, 2D node transforms, and overflow clipping specs.

use serde::{Deserialize, Serialize};

/// Positioning scheme for a widget node within its parent or viewport.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum PositionMode {
    /// Normal document flow with optional offset relative to its layout box.
    #[default]
    Relative,
    /// Positioned relative to its nearest positioned ancestor using inset edges.
    Absolute {
        top: Option<f32>,
        right: Option<f32>,
        bottom: Option<f32>,
        left: Option<f32>,
    },
    /// Scrolls normally until reaching `top`, then sticks to the scroll viewport edge.
    Sticky { top: f32 },
    /// Positioned relative to the viewport using inset edges.
    Fixed {
        top: Option<f32>,
        right: Option<f32>,
        bottom: Option<f32>,
        left: Option<f32>,
    },
}

/// 2D affine transform parameters applied around a normalized `origin` in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NodeTransform2D {
    pub translate: [f32; 2],
    pub scale: [f32; 2],
    pub rotate_deg: f32,
    pub skew_deg: [f32; 2],
    pub origin: [f32; 2],
}

impl Default for NodeTransform2D {
    fn default() -> Self {
        Self::identity()
    }
}

impl NodeTransform2D {
    /// Returns the identity transform centered at `[0.5, 0.5]`.
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            translate: [0.0, 0.0],
            scale: [1.0, 1.0],
            rotate_deg: 0.0,
            skew_deg: [0.0, 0.0],
            origin: [0.5, 0.5],
        }
    }

    /// Sets the 2D translation offset in logical pixels.
    #[must_use]
    pub const fn with_translate(mut self, x: f32, y: f32) -> Self {
        self.translate = [x, y];
        self
    }

    /// Sets the 2D scale factors along X and Y.
    #[must_use]
    pub const fn with_scale(mut self, sx: f32, sy: f32) -> Self {
        self.scale = [sx, sy];
        self
    }

    /// Sets the clockwise rotation angle in degrees.
    #[must_use]
    pub const fn with_rotate(mut self, deg: f32) -> Self {
        self.rotate_deg = deg;
        self
    }

    /// Sets the skew angles along X and Y in degrees.
    #[must_use]
    pub const fn with_skew(mut self, skew_x_deg: f32, skew_y_deg: f32) -> Self {
        self.skew_deg = [skew_x_deg, skew_y_deg];
        self
    }

    /// Sets the normalized transform origin (`[0.0, 0.0]` top-left, `[0.5, 0.5]` center).
    #[must_use]
    pub const fn with_origin(mut self, ox: f32, oy: f32) -> Self {
        self.origin = [ox, oy];
        self
    }

    /// Transforms a local `point` for a node with dimensions `rect_size`.
    ///
    /// Applies scale, skew, rotation around `origin * rect_size`, then translation.
    #[must_use]
    pub fn apply_point(&self, point: [f32; 2], rect_size: [f32; 2]) -> [f32; 2] {
        let ox = self.origin[0] * rect_size[0];
        let oy = self.origin[1] * rect_size[1];

        let px = (point[0] - ox) * self.scale[0];
        let py = (point[1] - oy) * self.scale[1];

        let tan_x = self.skew_deg[0].to_radians().tan();
        let tan_y = self.skew_deg[1].to_radians().tan();
        let kx = px + py * tan_x;
        let ky = py + px * tan_y;

        let (sin_r, cos_r) = self.rotate_deg.to_radians().sin_cos();
        let rx = kx * cos_r - ky * sin_r;
        let ry = kx * sin_r + ky * cos_r;

        [rx + ox + self.translate[0], ry + oy + self.translate[1]]
    }
}

/// Overflow clipping behavior for a widget container.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum OverflowClip {
    /// Descendants may paint outside the container bounds.
    #[default]
    Visible,
    /// Descendants are clipped to the rectangular container bounds.
    Hidden,
    /// Descendants are clipped to a rounded rectangle with the given corner radius.
    RoundedHidden(f32),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_transform_preserves_point() {
        let t = NodeTransform2D::identity();
        let out = t.apply_point([25.0, 40.0], [100.0, 80.0]);
        assert!((out[0] - 25.0).abs() < 1e-5);
        assert!((out[1] - 40.0).abs() < 1e-5);
    }

    #[test]
    fn scale_and_translate_around_center_origin() {
        let t = NodeTransform2D::identity()
            .with_scale(2.0, 3.0)
            .with_translate(5.0, -10.0);
        // origin = (50, 50), point = (60, 55) -> rel (10, 5) -> scaled (20, 15)
        // -> + origin (70, 65) + translate (75, 55)
        let out = t.apply_point([60.0, 55.0], [100.0, 100.0]);
        assert!((out[0] - 75.0).abs() < 1e-4);
        assert!((out[1] - 55.0).abs() < 1e-4);
    }

    #[test]
    fn rotate_90_degrees_around_center() {
        let t = NodeTransform2D::identity().with_rotate(90.0);
        // origin = (50, 50), point = (60, 50) -> rel (10, 0) -> rot90 (0, 10) -> (50, 60)
        let out = t.apply_point([60.0, 50.0], [100.0, 100.0]);
        assert!((out[0] - 50.0).abs() < 1e-4);
        assert!((out[1] - 60.0).abs() < 1e-4);
    }

    #[test]
    fn skew_45_degrees_shifts_coordinates_by_tan() {
        let t = NodeTransform2D::identity().with_skew(45.0, 0.0);
        // origin = (50, 50), point = (50, 60) -> rel (0, 10) -> kx = 0 + 10 * tan(45°) = 10 -> (60, 60)
        let out = t.apply_point([50.0, 60.0], [100.0, 100.0]);
        assert!((out[0] - 60.0).abs() < 1e-4);
        assert!((out[1] - 60.0).abs() < 1e-4);
    }
}
