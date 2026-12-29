//! One-call semantic style recipes derived from [`DesignTokens`].

use super::design_tokens::DesignTokens;

/// Semantic visual intent for badges, callouts, and status surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceIntent {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

/// Resolved visual box recipe applicable to any container primitive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceStyle {
    pub bg: [f32; 4],
    pub border: [f32; 4],
    pub fg: [f32; 4],
    pub radius: f32,
    pub padding: f32,
}

/// Resolves a soft tinted callout/badge recipe matching `intent`.
#[must_use]
pub fn callout_style(tokens: &DesignTokens, intent: SurfaceIntent) -> SurfaceStyle {
    let p = tokens.palette;
    let tint = match intent {
        SurfaceIntent::Neutral => p.surface_elevated,
        SurfaceIntent::Accent => p.accent,
        SurfaceIntent::Success => p.success,
        SurfaceIntent::Warning => p.warning,
        SurfaceIntent::Danger => p.danger,
    };
    let bg = match intent {
        SurfaceIntent::Neutral => p.surface_elevated,
        _ => [tint[0], tint[1], tint[2], 0.14],
    };
    SurfaceStyle {
        bg,
        border: [tint[0], tint[1], tint[2], 0.42],
        fg: p.fg,
        radius: tokens.corners.base_radius().min(16.0),
        padding: tokens.space(3),
    }
}

/// Resolves a standard elevated card recipe.
#[must_use]
pub fn card_style(tokens: &DesignTokens) -> SurfaceStyle {
    SurfaceStyle {
        bg: tokens.palette.surface,
        border: tokens.palette.border,
        fg: tokens.palette.fg,
        radius: tokens.corners.base_radius().min(20.0),
        padding: tokens.space(4),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callout_tints_accent_and_card_uses_surface() {
        let tokens = DesignTokens::default();
        let warn = callout_style(&tokens, SurfaceIntent::Warning);
        assert!(warn.bg[3] < 0.5);
        assert_eq!(card_style(&tokens).bg, tokens.palette.surface);
    }
}
