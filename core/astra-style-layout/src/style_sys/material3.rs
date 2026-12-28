//! Material 3 Expressive tonal palettes, semantic color roles, state layers, and shape morphing.

use crate::tokens::{Color, ThemeMode, ThemeTokens};
use serde::{Deserialize, Serialize};

/// Perceptual tonal ramp generated from a single seed color's hue and saturation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TonalPalette {
    hue_deg: f32,
    saturation: f32,
}

impl TonalPalette {
    /// Derives a tonal palette from an arbitrary RGB seed color with an explicit saturation cap.
    #[must_use]
    pub fn from_color(seed: Color, saturation_scale: f32) -> Self {
        let (h, s, _) = rgb_to_hsl(seed.r, seed.g, seed.b);
        Self {
            hue_deg: h,
            saturation: (s * saturation_scale).clamp(0.0, 1.0),
        }
    }

    /// Samples a tone in `0..=100` (`0` = pure black, `100` = pure white).
    #[must_use]
    pub fn tone(&self, level: u8) -> Color {
        let l = (level.min(100) as f32) / 100.0;
        if level == 0 {
            return Color::BLACK;
        }
        if level >= 100 {
            return Color::WHITE;
        }
        let (r, g, b) = hsl_to_rgb(self.hue_deg, self.saturation, l);
        Color::rgba(r, g, b, 1.0)
    }

    /// Creates a palette shifted by `hue_shift_deg` degrees around the color wheel.
    #[must_use]
    pub fn shifted(&self, hue_shift_deg: f32, saturation: f32) -> Self {
        Self {
            hue_deg: (self.hue_deg + hue_shift_deg).rem_euclid(360.0),
            saturation: saturation.clamp(0.0, 1.0),
        }
    }
}

/// Complete Material 3 semantic color roles derived from a seed color.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Material3ColorScheme {
    pub primary: Color,
    pub on_primary: Color,
    pub primary_container: Color,
    pub on_primary_container: Color,
    pub secondary: Color,
    pub on_secondary: Color,
    pub secondary_container: Color,
    pub tertiary: Color,
    pub on_tertiary: Color,
    pub surface: Color,
    pub surface_container_lowest: Color,
    pub surface_container_low: Color,
    pub surface_container: Color,
    pub surface_container_high: Color,
    pub surface_container_highest: Color,
    pub on_surface: Color,
    pub on_surface_variant: Color,
    pub outline: Color,
    pub outline_variant: Color,
    pub error: Color,
    pub on_error: Color,
}

impl Material3ColorScheme {
    /// Generates a dark or light Material 3 color scheme from a single seed color.
    #[must_use]
    pub fn from_seed(seed: Color, dark: bool) -> Self {
        let primary_p = TonalPalette::from_color(seed, 1.0);
        let secondary_p = primary_p.shifted(0.0, 0.28);
        let tertiary_p = primary_p.shifted(60.0, 0.45);
        let neutral_p = primary_p.shifted(0.0, 0.08);
        let neutral_var_p = primary_p.shifted(0.0, 0.14);
        let error_p = TonalPalette::from_color(Color::rgba(0.73, 0.10, 0.10, 1.0), 1.0);

        if dark {
            Self {
                primary: primary_p.tone(76),
                on_primary: primary_p.tone(20),
                primary_container: primary_p.tone(30),
                on_primary_container: primary_p.tone(90),
                secondary: secondary_p.tone(78),
                on_secondary: secondary_p.tone(20),
                secondary_container: secondary_p.tone(28),
                tertiary: tertiary_p.tone(78),
                on_tertiary: tertiary_p.tone(20),
                surface: neutral_p.tone(8),
                surface_container_lowest: neutral_p.tone(4),
                surface_container_low: neutral_p.tone(10),
                surface_container: neutral_p.tone(13),
                surface_container_high: neutral_p.tone(17),
                surface_container_highest: neutral_p.tone(22),
                on_surface: neutral_p.tone(91),
                on_surface_variant: neutral_var_p.tone(72),
                outline: neutral_var_p.tone(54),
                outline_variant: neutral_var_p.tone(26),
                error: error_p.tone(78),
                on_error: error_p.tone(20),
            }
        } else {
            Self {
                primary: primary_p.tone(42),
                on_primary: primary_p.tone(100),
                primary_container: primary_p.tone(90),
                on_primary_container: primary_p.tone(14),
                secondary: secondary_p.tone(40),
                on_secondary: secondary_p.tone(100),
                secondary_container: secondary_p.tone(90),
                tertiary: tertiary_p.tone(40),
                on_tertiary: tertiary_p.tone(100),
                surface: neutral_p.tone(98),
                surface_container_lowest: neutral_p.tone(100),
                surface_container_low: neutral_p.tone(96),
                surface_container: neutral_p.tone(94),
                surface_container_high: neutral_p.tone(91),
                surface_container_highest: neutral_p.tone(88),
                on_surface: neutral_p.tone(12),
                on_surface_variant: neutral_var_p.tone(36),
                outline: neutral_var_p.tone(50),
                outline_variant: neutral_var_p.tone(82),
                error: error_p.tone(40),
                on_error: error_p.tone(100),
            }
        }
    }

    /// Lowers this scheme into core [`ThemeTokens`] for existing Astra style resolution.
    #[must_use]
    pub fn to_theme_tokens(&self, dark: bool) -> ThemeTokens {
        ThemeTokens {
            mode: if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            background: self.surface,
            surface: self.surface_container,
            foreground: self.on_surface,
            accent: self.primary,
            default_font_size: 14.0,
            button_radius: 8.0,
        }
    }
}

/// Interactive Material 3 state-layer overlay opacity roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StateLayerRole {
    Hover,
    Focus,
    Press,
    Drag,
}

impl StateLayerRole {
    /// Standard Material 3 state-layer alpha.
    #[must_use]
    pub const fn opacity(self) -> f32 {
        match self {
            Self::Hover => 0.08,
            Self::Focus | Self::Press => 0.10,
            Self::Drag => 0.16,
        }
    }

    /// Alpha-composites `overlay` over `base` using this role's opacity.
    #[must_use]
    pub fn apply(self, base: Color, overlay: Color) -> Color {
        let a = self.opacity();
        let inv = 1.0 - a;
        Color::rgba(
            base.r * inv + overlay.r * a,
            base.g * inv + overlay.g * a,
            base.b * inv + overlay.b * a,
            base.a,
        )
    }
}

/// Material 3 corner-radius scale tokens in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShapeScale {
    pub none: f32,
    pub extra_small: f32,
    pub small: f32,
    pub medium: f32,
    pub large: f32,
    pub extra_large: f32,
    pub full: f32,
}

impl Default for ShapeScale {
    fn default() -> Self {
        Self {
            none: 0.0,
            extra_small: 4.0,
            small: 8.0,
            medium: 12.0,
            large: 16.0,
            extra_large: 28.0,
            full: 9999.0,
        }
    }
}

/// Material 3 Expressive corner-radius morph (e.g., pill at rest -> squircle while pressed).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShapeMorph {
    pub rest_radius: f32,
    pub pressed_radius: f32,
}

impl ShapeMorph {
    /// Interpolates between `rest_radius` (`t = 0.0`) and `pressed_radius` (`t = 1.0`).
    #[must_use]
    pub fn lerp(self, t: f32) -> f32 {
        let clamped = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.rest_radius + (self.pressed_radius - self.rest_radius) * clamped
    }
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < 1e-6 {
        ((g - b) / d).rem_euclid(6.0)
    } else if (max - g).abs() < 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

fn hsl_to_rgb(h_deg: f32, s: f32, l: f32) -> (f32, f32, f32) {
    let h = h_deg.rem_euclid(360.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r1, g1, b1) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        (r1 + m).clamp(0.0, 1.0),
        (g1 + m).clamp(0.0, 1.0),
        (b1 + m).clamp(0.0, 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tonal_palette_orders_luminance_and_extremes() {
        let palette = TonalPalette::from_color(Color::from_hex("#4C8DFF").unwrap(), 1.0);
        assert_eq!(palette.tone(0), Color::BLACK);
        assert_eq!(palette.tone(100), Color::WHITE);
        let dark = palette.tone(15);
        let mid = palette.tone(50);
        let light = palette.tone(85);
        assert!(dark.r + dark.g + dark.b < mid.r + mid.g + mid.b);
        assert!(mid.r + mid.g + mid.b < light.r + light.g + light.b);
    }

    #[test]
    fn color_scheme_generates_distinct_dark_and_light_roles() {
        let seed = Color::from_hex("#6750A4").unwrap();
        let dark = Material3ColorScheme::from_seed(seed, true);
        let light = Material3ColorScheme::from_seed(seed, false);
        assert!(dark.surface.r < 0.2);
        assert!(dark.on_surface.r > 0.8);
        assert!(light.surface.r > 0.9);
        assert!(light.on_surface.r < 0.2);
        assert_eq!(dark.to_theme_tokens(true).mode, ThemeMode::Dark);
        assert_eq!(light.to_theme_tokens(false).mode, ThemeMode::Light);
    }

    #[test]
    fn state_layer_and_shape_morph_behave_cleanly() {
        let blended = StateLayerRole::Press.apply(Color::BLACK, Color::WHITE);
        assert!((blended.r - 0.10).abs() < 1e-5);
        assert_eq!(StateLayerRole::Drag.opacity(), 0.16);
        let morph = ShapeMorph {
            rest_radius: 28.0,
            pressed_radius: 8.0,
        };
        assert!((morph.lerp(0.0) - 28.0).abs() < 1e-5);
        assert!((morph.lerp(0.5) - 18.0).abs() < 1e-5);
        assert!((morph.lerp(1.0) - 8.0).abs() < 1e-5);
        assert!((morph.lerp(f32::NAN) - 28.0).abs() < 1e-5);
    }
}
