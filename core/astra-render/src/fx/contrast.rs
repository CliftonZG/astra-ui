//! WCAG relative luminance, contrast ratio checker, and automatic foreground solver.

/// Computes WCAG 2.x relative luminance for an sRGB `[r, g, b]` triple in `0.0..=1.0`.
#[must_use]
pub fn relative_luminance(rgb: [f32; 3]) -> f32 {
    let lin = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
}

/// Computes the WCAG 2.x contrast ratio (`1.0..=21.0`) between two sRGB colors.
#[must_use]
pub fn contrast_ratio(a: [f32; 3], b: [f32; 3]) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Returns `true` when the pair meets WCAG AA normal-text contrast (`>= 4.5:1`).
#[must_use]
pub fn meets_wcag_aa(fg: [f32; 3], bg: [f32; 3]) -> bool {
    contrast_ratio(fg, bg) >= 4.5
}

/// Picks whichever of `light` or `dark` yields higher contrast against `background`.
#[must_use]
pub fn pick_foreground(background: [f32; 3], light: [f32; 3], dark: [f32; 3]) -> [f32; 3] {
    if contrast_ratio(light, background) >= contrast_ratio(dark, background) {
        light
    } else {
        dark
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_white_ratio_and_auto_foreground() {
        let ratio = contrast_ratio([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        assert!((ratio - 21.0).abs() < 0.01);
        assert!(meets_wcag_aa([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]));
        assert_eq!(
            pick_foreground([0.05, 0.05, 0.08], [1.0, 1.0, 1.0], [0.0, 0.0, 0.0]),
            [1.0, 1.0, 1.0]
        );
    }
}
