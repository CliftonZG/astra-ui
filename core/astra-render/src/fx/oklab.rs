//! Perceptual Oklab color-space conversion and interpolation for vibrant gradients and hovers.

use crate::display_list::ColorRgba;

/// A color in the perceptual Oklab color space with straight alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
    pub alpha: f32,
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

impl Oklab {
    /// Converts a straight-alpha sRGB [`ColorRgba`] into [`Oklab`].
    #[must_use]
    pub fn from_rgba(c: ColorRgba) -> Self {
        let r = srgb_to_linear(c.r);
        let g = srgb_to_linear(c.g);
        let b = srgb_to_linear(c.b);

        let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
        let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
        let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;

        let l_ = l.max(0.0).cbrt();
        let m_ = m.max(0.0).cbrt();
        let s_ = s.max(0.0).cbrt();

        Self {
            l: 0.210_454_26 * l_ + 0.793_617_8 * m_ - 0.004_072_047 * s_,
            a: 1.977_998_5 * l_ - 2.428_592_2 * m_ + 0.450_593_7 * s_,
            b: 0.025_904_037 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_,
            alpha: c.a.clamp(0.0, 1.0),
        }
    }

    /// Converts this [`Oklab`] color back into clamped straight-alpha sRGB [`ColorRgba`].
    #[must_use]
    pub fn to_rgba(self) -> ColorRgba {
        let l_ = self.l + 0.396_337_78 * self.a + 0.215_803_76 * self.b;
        let m_ = self.l - 0.105_561_346 * self.a - 0.063_854_17 * self.b;
        let s_ = self.l - 0.089_484_18 * self.a - 1.291_485_5 * self.b;

        let l = l_ * l_ * l_;
        let m = m_ * m_ * m_;
        let s = s_ * s_ * s_;

        let r = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s;
        let g = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s;
        let b = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;

        ColorRgba {
            r: linear_to_srgb(r),
            g: linear_to_srgb(g),
            b: linear_to_srgb(b),
            a: self.alpha.clamp(0.0, 1.0),
        }
    }
}

/// Perceptually interpolates two sRGB [`ColorRgba`] values in Oklab space (`t` clamped to `0.0..=1.0`).
#[must_use]
pub fn lerp_oklab(a: ColorRgba, b: ColorRgba, t: f32) -> ColorRgba {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let oa = Oklab::from_rgba(a);
    let ob = Oklab::from_rgba(b);
    Oklab {
        l: oa.l + (ob.l - oa.l) * t,
        a: oa.a + (ob.a - oa.a) * t,
        b: oa.b + (ob.b - oa.b) * t,
        alpha: oa.alpha + (ob.alpha - oa.alpha) * t,
    }
    .to_rgba()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklab_roundtrip_preserves_srgb_colors() {
        let samples = [
            ColorRgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
            ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            ColorRgba { r: 0.2, g: 0.5, b: 0.95, a: 0.8 },
            ColorRgba { r: 0.95, g: 0.35, b: 0.15, a: 0.6 },
        ];
        for c in samples {
            let rt = Oklab::from_rgba(c).to_rgba();
            assert!((rt.r - c.r).abs() < 1e-3, "r mismatch: {c:?} vs {rt:?}");
            assert!((rt.g - c.g).abs() < 1e-3, "g mismatch: {c:?} vs {rt:?}");
            assert!((rt.b - c.b).abs() < 1e-3, "b mismatch: {c:?} vs {rt:?}");
            assert!((rt.a - c.a).abs() < 1e-5, "a mismatch: {c:?} vs {rt:?}");
        }
    }

    #[test]
    fn oklab_midpoint_stays_brighter_than_srgb_for_complements() {
        let blue = ColorRgba { r: 0.1, g: 0.35, b: 0.95, a: 1.0 };
        let orange = ColorRgba { r: 0.98, g: 0.5, b: 0.1, a: 1.0 };
        let ok_mid = lerp_oklab(blue, orange, 0.5);
        let srgb_mid = ColorRgba {
            r: 0.5 * (blue.r + orange.r),
            g: 0.5 * (blue.g + orange.g),
            b: 0.5 * (blue.b + orange.b),
            a: 1.0,
        };
        let ok_l = Oklab::from_rgba(ok_mid).l;
        let srgb_l = Oklab::from_rgba(srgb_mid).l;
        assert!(ok_l > srgb_l, "expected Oklab midpoint L ({ok_l}) > sRGB midpoint L ({srgb_l})");
    }
}
