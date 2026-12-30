//! Shared-element hero geometry transition interpolator.

/// Axis-aligned rectangle with corner radius for hero element transitions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeroGeometry {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
}

impl HeroGeometry {
    /// Linearly interpolates between `self` and `target` at normalized progress `t` in `[0, 1]`.
    #[must_use]
    pub fn lerp(self, target: Self, t: f32) -> Self {
        let k = t.clamp(0.0, 1.0);
        Self {
            x: self.x + (target.x - self.x) * k,
            y: self.y + (target.y - self.y) * k,
            width: self.width + (target.width - self.width) * k,
            height: self.height + (target.height - self.height) * k,
            radius: self.radius + (target.radius - self.radius) * k,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolates_rect_and_radius_cleanly() {
        let a = HeroGeometry {
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 60.0,
            radius: 12.0,
        };
        let b = HeroGeometry {
            x: 40.0,
            y: 80.0,
            width: 200.0,
            height: 160.0,
            radius: 0.0,
        };
        let mid = a.lerp(b, 0.5);
        assert_eq!(mid.x, 20.0);
        assert_eq!(mid.width, 150.0);
        assert_eq!(mid.radius, 6.0);
    }
}
