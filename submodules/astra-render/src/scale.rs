//! Physical pixels per layout unit, shared by rendering, layout and input.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PixelScale(f32);

impl PixelScale {
    /// Combine display density with interface zoom before clamping to the renderer range.
    pub fn new(display_density: f32, zoom: f32) -> Self {
        let valid = |value: f32| {
            if value.is_finite() && value > 0. {
                value
            } else {
                1.
            }
        };
        Self((valid(display_density) * valid(zoom)).clamp(0.5, 4.0))
    }

    pub fn factor(self) -> f32 {
        self.0
    }

    pub fn logical(self, x: f32, y: f32) -> (f32, f32) {
        (x / self.0, y / self.0)
    }

    /// Preserve a stationary pointer's physical position when the scale changes.
    pub fn remap(self, point: (f32, f32), next: Self) -> (f32, f32) {
        next.logical(point.0 * self.0, point.1 * self.0)
    }
}

#[test]
fn pointer_and_viewport_share_the_same_pixel_grid() {
    let initial = PixelScale::new(1., 1.);
    for density in [1., 1.25, 2., 3.] {
        for zoom in [0.85, 0.95, 1., 1.05, 1.35] {
            let next = PixelScale::new(density, zoom);
            let (w, h) = next.logical(1440., 900.);
            assert_eq!(initial.remap((720., 450.), next), (w / 2., h / 2.));
            assert!((hairline(next) - 1.).abs() < 1e-6);
        }
    }
    assert_eq!(PixelScale::new(1., 0.85).factor(), 0.85);
    assert_eq!(PixelScale::new(f32::NAN, 0.), initial);

    fn hairline(scale: PixelScale) -> f32 {
        crate::hairline_width(scale.factor()) * scale.factor()
    }
}
