//! Semantic DynamicType / font-scale ramp calculator (iOS Dynamic Type / Material type scale).

/// Semantic typography token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    Display,
    Title,
    Headline,
    Body,
    Callout,
    Caption,
}

/// Computes scaled font size (px) and line height (px) for a [`TextStyle`].
#[must_use]
pub fn dynamic_type_metrics(style: TextStyle, user_scale: f32) -> (f32, f32) {
    let (base, leading) = match style {
        TextStyle::Display => (32.0, 1.18),
        TextStyle::Title => (22.0, 1.24),
        TextStyle::Headline => (17.0, 1.30),
        TextStyle::Body => (15.0, 1.42),
        TextStyle::Callout => (13.0, 1.38),
        TextStyle::Caption => (11.0, 1.32),
    };
    let scale = user_scale.clamp(0.75, 2.5);
    let size = (base * scale * 2.0).round() / 2.0;
    let line_height = (size * leading).round();
    (size, line_height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_clamped_and_preserves_hierarchy() {
        let (body_1x, lh_1x) = dynamic_type_metrics(TextStyle::Body, 1.0);
        let (body_2x, _) = dynamic_type_metrics(TextStyle::Body, 2.0);
        let (title_1x, _) = dynamic_type_metrics(TextStyle::Title, 1.0);
        assert!(title_1x > body_1x);
        assert_eq!(body_2x, 30.0);
        assert!(lh_1x > body_1x);
        assert_eq!(dynamic_type_metrics(TextStyle::Body, 99.0).0, 37.5);
    }
}
