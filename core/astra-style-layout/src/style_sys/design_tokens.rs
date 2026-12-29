//! Unified semantic design-token scale with built-in visual mood presets.
//!
//! Covers spacing, radii, density, and contrast-checked surface/accent palettes so
//! every existing primitive can be themed consistently without hand-picking raw floats.

/// Visual density mode adjusting padding, control heights, and row spacing globally.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DensityMode {
    Compact,
    #[default]
    Comfortable,
    Touch,
}

impl DensityMode {
    /// Multiplier applied to base spacing and padding tokens.
    #[must_use]
    pub const fn spacing_scale(self) -> f32 {
        match self {
            Self::Compact => 0.75,
            Self::Comfortable => 1.0,
            Self::Touch => 1.35,
        }
    }

    /// Minimum interactive target height (logical px) for accessibility and ergonomics.
    #[must_use]
    pub const fn min_control_height(self) -> f32 {
        match self {
            Self::Compact => 28.0,
            Self::Comfortable => 36.0,
            Self::Touch => 48.0,
        }
    }
}

/// Global corner-radius mood applied across cards, buttons, and inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CornerMood {
    Sharp,
    #[default]
    Balanced,
    Rounded,
    Pill,
}

impl CornerMood {
    /// Returns the base radius (px) for standard surfaces/buttons.
    #[must_use]
    pub const fn base_radius(self) -> f32 {
        match self {
            Self::Sharp => 2.0,
            Self::Balanced => 8.0,
            Self::Rounded => 14.0,
            Self::Pill => 999.0,
        }
    }
}

/// Complete semantic color palette (RGBA floats in `0.0..=1.0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SemanticPalette {
    pub bg: [f32; 4],
    pub surface: [f32; 4],
    pub surface_elevated: [f32; 4],
    pub border: [f32; 4],
    pub fg: [f32; 4],
    pub fg_muted: [f32; 4],
    pub accent: [f32; 4],
    pub accent_fg: [f32; 4],
    pub success: [f32; 4],
    pub warning: [f32; 4],
    pub danger: [f32; 4],
}

impl SemanticPalette {
    /// Clean neutral dark theme.
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            bg: [0.06, 0.07, 0.09, 1.0],
            surface: [0.10, 0.11, 0.14, 1.0],
            surface_elevated: [0.14, 0.16, 0.20, 1.0],
            border: [0.22, 0.25, 0.30, 1.0],
            fg: [0.95, 0.96, 0.98, 1.0],
            fg_muted: [0.64, 0.68, 0.75, 1.0],
            accent: [0.28, 0.56, 0.98, 1.0],
            accent_fg: [1.0, 1.0, 1.0, 1.0],
            success: [0.18, 0.78, 0.48, 1.0],
            warning: [0.96, 0.68, 0.16, 1.0],
            danger: [0.92, 0.28, 0.30, 1.0],
        }
    }

    /// Clean daylight light theme.
    #[must_use]
    pub const fn light() -> Self {
        Self {
            bg: [0.97, 0.97, 0.98, 1.0],
            surface: [1.0, 1.0, 1.0, 1.0],
            surface_elevated: [0.94, 0.95, 0.97, 1.0],
            border: [0.82, 0.85, 0.89, 1.0],
            fg: [0.09, 0.10, 0.13, 1.0],
            fg_muted: [0.40, 0.44, 0.50, 1.0],
            accent: [0.12, 0.42, 0.90, 1.0],
            accent_fg: [1.0, 1.0, 1.0, 1.0],
            success: [0.10, 0.58, 0.34, 1.0],
            warning: [0.78, 0.46, 0.04, 1.0],
            danger: [0.78, 0.16, 0.18, 1.0],
        }
    }

    /// Warm low-glare sepia reading theme for long research sessions.
    #[must_use]
    pub const fn sepia() -> Self {
        Self {
            bg: [0.96, 0.93, 0.86, 1.0],
            surface: [0.99, 0.96, 0.90, 1.0],
            surface_elevated: [0.92, 0.88, 0.79, 1.0],
            border: [0.78, 0.72, 0.62, 1.0],
            fg: [0.20, 0.16, 0.12, 1.0],
            fg_muted: [0.46, 0.40, 0.32, 1.0],
            accent: [0.58, 0.34, 0.16, 1.0],
            accent_fg: [1.0, 0.98, 0.94, 1.0],
            success: [0.18, 0.52, 0.28, 1.0],
            warning: [0.72, 0.44, 0.08, 1.0],
            danger: [0.72, 0.20, 0.16, 1.0],
        }
    }

    /// Colorblind-safe scientific palette (Okabe–Ito inspired blue/vermilion/green).
    #[must_use]
    pub const fn colorblind_safe() -> Self {
        Self {
            bg: [0.98, 0.98, 0.99, 1.0],
            surface: [1.0, 1.0, 1.0, 1.0],
            surface_elevated: [0.93, 0.95, 0.97, 1.0],
            border: [0.76, 0.80, 0.85, 1.0],
            fg: [0.06, 0.08, 0.12, 1.0],
            fg_muted: [0.34, 0.38, 0.45, 1.0],
            accent: [0.0, 0.45, 0.70, 1.0],
            accent_fg: [1.0, 1.0, 1.0, 1.0],
            success: [0.0, 0.62, 0.45, 1.0],
            warning: [0.90, 0.62, 0.0, 1.0],
            danger: [0.84, 0.37, 0.0, 1.0],
        }
    }
}

/// Complete design-token bundle passed cleanly through views.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DesignTokens {
    pub palette: SemanticPalette,
    pub density: DensityMode,
    pub corners: CornerMood,
}

impl Default for DesignTokens {
    fn default() -> Self {
        Self {
            palette: SemanticPalette::dark(),
            density: DensityMode::Comfortable,
            corners: CornerMood::Balanced,
        }
    }
}

impl DesignTokens {
    /// Returns a scaled spacing step (`1` = 4px, `2` = 8px, `4` = 16px, etc. at 1× density).
    #[must_use]
    pub fn space(&self, step: u8) -> f32 {
        (f32::from(step) * 4.0 * self.density.spacing_scale()).round()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_and_control_height_scale_with_density() {
        let mut t = DesignTokens::default();
        assert_eq!(t.space(4), 16.0);
        t.density = DensityMode::Compact;
        assert_eq!(t.space(4), 12.0);
        t.density = DensityMode::Touch;
        assert!(t.density.min_control_height() >= 48.0);
        assert!(t.corners.base_radius() > 0.0);
    }
}
