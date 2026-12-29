//! Composable scoped theme overrides so subtrees can tweak accent, density, or corners
//! without mutating global application state.

use super::design_tokens::{CornerMood, DensityMode, DesignTokens};

/// Partial override applied on top of an inherited [`DesignTokens`] bundle.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ThemePatch {
    pub accent: Option<[f32; 4]>,
    pub surface: Option<[f32; 4]>,
    pub density: Option<DensityMode>,
    pub corners: Option<CornerMood>,
}

impl ThemePatch {
    #[must_use]
    pub fn with_accent(mut self, rgba: [f32; 4]) -> Self {
        self.accent = Some(rgba);
        self
    }

    #[must_use]
    pub fn with_density(mut self, density: DensityMode) -> Self {
        self.density = Some(density);
        self
    }

    #[must_use]
    pub fn with_corners(mut self, corners: CornerMood) -> Self {
        self.corners = Some(corners);
        self
    }

    /// Merges this patch over `base`, leaving unspecified fields intact.
    #[must_use]
    pub fn apply(self, mut base: DesignTokens) -> DesignTokens {
        if let Some(a) = self.accent {
            base.palette.accent = a;
        }
        if let Some(s) = self.surface {
            base.palette.surface = s;
        }
        if let Some(d) = self.density {
            base.density = d;
        }
        if let Some(c) = self.corners {
            base.corners = c;
        }
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_overrides_only_specified_fields() {
        let base = DesignTokens::default();
        let patched = ThemePatch::default()
            .with_density(DensityMode::Compact)
            .with_corners(CornerMood::Pill)
            .apply(base);
        assert_eq!(patched.density, DensityMode::Compact);
        assert_eq!(patched.corners, CornerMood::Pill);
        assert_eq!(patched.palette.bg, base.palette.bg);
    }
}
