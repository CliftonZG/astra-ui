//! Color-vision-deficiency (CVD) simulation matrices for accessibility previews.

/// Supported color-vision-deficiency simulation modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CvdMode {
    Normal,
    Protanopia,
    Deuteranopia,
    Tritanopia,
    Achromatopsia,
}

/// Transforms an RGB triple (`0.0..=1.0`) to simulate how it appears under `mode`.
#[must_use]
pub fn simulate_cvd(rgb: [f32; 3], mode: CvdMode) -> [f32; 3] {
    let [r, g, b] = rgb;
    let out = match mode {
        CvdMode::Normal => [r, g, b],
        CvdMode::Protanopia => [
            0.567 * r + 0.433 * g,
            0.558 * r + 0.442 * g,
            0.242 * g + 0.758 * b,
        ],
        CvdMode::Deuteranopia => [
            0.625 * r + 0.375 * g,
            0.700 * r + 0.300 * g,
            0.300 * g + 0.700 * b,
        ],
        CvdMode::Tritanopia => [
            0.950 * r + 0.050 * g,
            0.433 * g + 0.567 * b,
            0.475 * g + 0.525 * b,
        ],
        CvdMode::Achromatopsia => {
            let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            [y, y, y]
        }
    };
    [out[0].clamp(0.0, 1.0), out[1].clamp(0.0, 1.0), out[2].clamp(0.0, 1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_is_identity_and_achromatopsia_desaturates() {
        let c = [0.8, 0.2, 0.4];
        assert_eq!(simulate_cvd(c, CvdMode::Normal), c);
        let gray = simulate_cvd(c, CvdMode::Achromatopsia);
        assert!((gray[0] - gray[1]).abs() < 1e-6);
        assert!((gray[1] - gray[2]).abs() < 1e-6);
    }
}
