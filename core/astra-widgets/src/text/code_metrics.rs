//! Damped zoom-aware code-editor typography and line-number gutter metrics.
//!
//! Scaling the line-number gutter linearly with code zoom wastes horizontal space on phones and
//! wide monitors alike. [`CodeEditorMetrics::compute`] scales the body font linearly while
//! damping the gutter font and sizing the strip to the actual digit count.

/// Layout metrics for a code editor surface at a given zoom scale and line count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CodeEditorMetrics {
    pub font_size: f32,
    pub gutter_font_size: f32,
    pub line_h: f32,
    pub char_w: f32,
    pub gutter_w: f32,
    pub caret_h: f32,
    pub gutter_digits: usize,
}

impl CodeEditorMetrics {
    /// Computes sleek, proportional editor metrics for `zoom_scale` and `line_count`.
    #[must_use]
    pub fn compute(zoom_scale: f32, line_count: usize) -> Self {
        let scale = if zoom_scale.is_finite() {
            zoom_scale.clamp(0.5, 4.0)
        } else {
            1.0
        };
        let gutter_digits = (line_count.max(1).ilog10() as usize + 1).max(2);
        let gutter_scale = (1.0 + (scale - 1.0) * 0.45).clamp(0.75, 1.45);
        let gutter_font_size = 11.0 * gutter_scale;
        let gutter_w = (gutter_digits as f32 * (7.0 * gutter_scale) + 18.0).clamp(32.0, 76.0);
        Self {
            font_size: 12.5 * scale,
            gutter_font_size,
            line_h: 20.0 * scale,
            char_w: 7.6 * scale,
            gutter_w,
            caret_h: (16.0 * scale).round(),
            gutter_digits,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gutter_stays_compact_across_zoom_and_line_counts() {
        let small = CodeEditorMetrics::compute(0.6, 10);
        let base = CodeEditorMetrics::compute(1.0, 10);
        let zoomed = CodeEditorMetrics::compute(2.5, 10);
        let huge = CodeEditorMetrics::compute(1.0, 10_000);

        assert_eq!(base.gutter_digits, 2);
        assert_eq!(huge.gutter_digits, 5);
        assert!(
            small.gutter_w >= 32.0 && small.gutter_w <= 36.0,
            "got {}",
            small.gutter_w
        );
        assert!(
            base.gutter_w >= 32.0 && base.gutter_w <= 34.0,
            "got {}",
            base.gutter_w
        );
        // Zooming 2.5x should keep gutter well below linear scaling (2.5 * 52 = 130).
        assert!(
            zoomed.gutter_w < 50.0,
            "expected sleek gutter, got {}",
            zoomed.gutter_w
        );
        assert!(huge.gutter_w > base.gutter_w && huge.gutter_w <= 76.0);
    }

    #[test]
    fn handles_non_finite_zoom_and_zero_lines() {
        let m = CodeEditorMetrics::compute(f32::NAN, 0);
        assert_eq!(m.gutter_digits, 2);
        assert!((m.font_size - 12.5).abs() < 1e-4);
    }
}
