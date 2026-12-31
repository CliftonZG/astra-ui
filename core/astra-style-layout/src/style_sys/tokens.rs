//! Design tokens, colors, lengths, theme definitions, and focused CSS stylesheet rules.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// RGBA color encoded in `0.0..=1.0` floating-point components.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const WHITE: Self = Self::rgba(1.0, 1.0, 1.0, 1.0);
    pub const BLACK: Self = Self::rgba(0.0, 0.0, 0.0, 1.0);
    pub const TRANSPARENT: Self = Self::rgba(0.0, 0.0, 0.0, 0.0);
    pub const BLUE: Self = Self::rgba(0.157, 0.471, 0.910, 1.0);

    #[must_use]
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Creates an opaque color from 8-bit `[r, g, b]` components.
    #[must_use]
    pub fn from_rgb8(rgb: [u8; 3]) -> Self {
        Self::rgba(
            f32::from(rgb[0]) / 255.0,
            f32::from(rgb[1]) / 255.0,
            f32::from(rgb[2]) / 255.0,
            1.0,
        )
    }

    /// Parses `#RRGGBB` or `#RRGGBBAA` hex strings.
    #[must_use]
    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().trim_start_matches('#');
        if s.len() != 6 && s.len() != 8 {
            return None;
        }
        let r = u8::from_str_radix(&s[0..2], 16).ok()? as f32 / 255.0;
        let g = u8::from_str_radix(&s[2..4], 16).ok()? as f32 / 255.0;
        let b = u8::from_str_radix(&s[4..6], 16).ok()? as f32 / 255.0;
        let a = if s.len() == 8 {
            u8::from_str_radix(&s[6..8], 16).ok()? as f32 / 255.0
        } else {
            1.0
        };
        Some(Self::rgba(r, g, b, a))
    }

    #[must_use]
    pub const fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }

    /// Linearly mixes `self` toward `other` by `t` in `0.0..=1.0`.
    #[must_use]
    pub fn mix(self, other: Self, t: f32) -> Self {
        let k = t.clamp(0.0, 1.0);
        Self::rgba(
            self.r + (other.r - self.r) * k,
            self.g + (other.g - self.g) * k,
            self.b + (other.b - self.b) * k,
            self.a + (other.a - self.a) * k,
        )
    }

    /// WCAG relative luminance of the RGB channels, ignoring alpha.
    #[must_use]
    pub fn relative_luminance(self) -> f32 {
        let linear = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }
}

impl From<[f32; 4]> for Color {
    fn from([r, g, b, a]: [f32; 4]) -> Self {
        Self::rgba(r, g, b, a)
    }
}

impl From<[f32; 3]> for Color {
    fn from([r, g, b]: [f32; 3]) -> Self {
        Self::rgba(r, g, b, 1.0)
    }
}

impl From<[u8; 3]> for Color {
    fn from(rgb: [u8; 3]) -> Self {
        Self::from_rgb8(rgb)
    }
}

impl From<(f32, f32, f32, f32)> for Color {
    fn from((r, g, b, a): (f32, f32, f32, f32)) -> Self {
        Self::rgba(r, g, b, a)
    }
}

impl From<Color> for [f32; 4] {
    fn from(c: Color) -> Self {
        c.to_array()
    }
}

/// Dimension unit used by style modifiers and layout constraints.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum Length {
    Px(f32),
    Percent(f32),
    Fill,
    #[default]
    Auto,
}

/// Edge insets in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    #[must_use]
    pub const fn all(v: f32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    #[must_use]
    pub const fn symmetric(vertical: f32, horizontal: f32) -> Self {
        Self {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }
}

/// Typographic weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FontWeight {
    Light,
    #[default]
    Regular,
    Medium,
    SemiBold,
    Bold,
}

/// Elevation shadow token.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum Shadow {
    #[default]
    None,
    Small,
    Medium,
    Large,
}

/// Border specification.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Border {
    pub width: f32,
    pub color: Color,
}

/// Light or dark semantic theme polarity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
}

/// Semantic theme tokens driving baseline defaults across components.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThemeTokens {
    pub mode: ThemeMode,
    pub background: Color,
    pub surface: Color,
    pub foreground: Color,
    pub accent: Color,
    pub default_font_size: f32,
    #[serde(default = "default_button_radius")]
    pub button_radius: f32,
}

fn default_button_radius() -> f32 {
    8.0
}

impl ThemeTokens {
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            background: Color::rgba(0.08, 0.09, 0.11, 1.0),
            surface: Color::rgba(0.13, 0.15, 0.18, 1.0),
            foreground: Color::rgba(0.93, 0.94, 0.96, 1.0),
            accent: Color::BLUE,
            default_font_size: 14.0,
            button_radius: 8.0,
        }
    }

    #[must_use]
    pub const fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            background: Color::rgba(0.98, 0.98, 0.99, 1.0),
            surface: Color::WHITE,
            foreground: Color::rgba(0.10, 0.12, 0.15, 1.0),
            accent: Color::BLUE,
            default_font_size: 14.0,
            button_radius: 8.0,
        }
    }

    /// Warm low-glare sepia theme for extended reading, lab notebooks, and research tools.
    #[must_use]
    pub const fn sepia() -> Self {
        Self {
            mode: ThemeMode::Light,
            background: Color::rgba(0.96, 0.93, 0.86, 1.0),
            surface: Color::rgba(0.99, 0.96, 0.90, 1.0),
            foreground: Color::rgba(0.19, 0.15, 0.11, 1.0),
            accent: Color::rgba(0.58, 0.34, 0.16, 1.0),
            default_font_size: 14.0,
            button_radius: 8.0,
        }
    }

    /// High-contrast dark theme tuned for WCAG AAA legibility and outdoor/field readability.
    #[must_use]
    pub const fn high_contrast_dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            background: Color::rgba(0.02, 0.02, 0.03, 1.0),
            surface: Color::rgba(0.08, 0.09, 0.11, 1.0),
            foreground: Color::WHITE,
            accent: Color::rgba(0.35, 0.72, 1.0, 1.0),
            default_font_size: 15.0,
            button_radius: 6.0,
        }
    }

    /// Colorblind-safe scientific light theme (Okabe–Ito inspired blue accent).
    #[must_use]
    pub const fn colorblind_safe() -> Self {
        Self {
            mode: ThemeMode::Light,
            background: Color::rgba(0.97, 0.98, 0.99, 1.0),
            surface: Color::WHITE,
            foreground: Color::rgba(0.06, 0.08, 0.12, 1.0),
            accent: Color::rgba(0.0, 0.45, 0.70, 1.0),
            default_font_size: 14.0,
            button_radius: 8.0,
        }
    }

    /// Derives a harmonious dark or light theme tinted subtly from any brand `seed` color.
    #[must_use]
    pub fn from_seed(seed: Color, mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self {
                mode,
                background: Color::rgba(0.07, 0.08, 0.10, 1.0).mix(seed, 0.06),
                surface: Color::rgba(0.12, 0.14, 0.17, 1.0).mix(seed, 0.09),
                foreground: Color::rgba(0.94, 0.95, 0.97, 1.0),
                accent: seed,
                default_font_size: 14.0,
                button_radius: 8.0,
            },
            ThemeMode::Light => Self {
                mode,
                background: Color::rgba(0.98, 0.98, 0.99, 1.0).mix(seed, 0.04),
                surface: Color::WHITE,
                foreground: Color::rgba(0.09, 0.11, 0.14, 1.0),
                accent: seed,
                default_font_size: 14.0,
                button_radius: 8.0,
            },
        }
    }

    /// Fluent builder overriding `accent` across all primitives using this theme.
    #[must_use]
    pub const fn with_accent(mut self, accent: Color) -> Self {
        self.accent = accent;
        self
    }

    /// Fluent builder overriding `surface` across cards, inputs, and plots.
    #[must_use]
    pub const fn with_surface(mut self, surface: Color) -> Self {
        self.surface = surface;
        self
    }

    /// Fluent builder overriding `background`.
    #[must_use]
    pub const fn with_background(mut self, background: Color) -> Self {
        self.background = background;
        self
    }

    /// Fluent builder overriding `foreground`.
    #[must_use]
    pub const fn with_foreground(mut self, foreground: Color) -> Self {
        self.foreground = foreground;
        self
    }

    /// Fluent builder overriding `button_radius`.
    #[must_use]
    pub fn with_button_radius(mut self, radius: f32) -> Self {
        self.button_radius = radius.max(0.0);
        self
    }

    /// Fluent builder overriding `default_font_size`.
    #[must_use]
    pub fn with_font_size(mut self, size: f32) -> Self {
        self.default_font_size = size.clamp(9.0, 48.0);
        self
    }

    /// Subtle hairline border color derived from the active theme mode.
    #[must_use]
    pub const fn border(&self) -> Color {
        match self.mode {
            ThemeMode::Dark => Color::rgba(1.0, 1.0, 1.0, 0.10),
            ThemeMode::Light => Color::rgba(0.0, 0.0, 0.0, 0.10),
        }
    }

    /// Secondary/muted foreground color for captions and metadata.
    #[must_use]
    pub const fn muted_foreground(&self) -> Color {
        match self.mode {
            ThemeMode::Dark => Color::rgba(0.60, 0.65, 0.72, 1.0),
            ThemeMode::Light => Color::rgba(0.42, 0.46, 0.52, 1.0),
        }
    }

    /// Semantic status colors (opt-in helpers; safe defaults for both modes).
    #[must_use]
    pub const fn success(&self) -> Color {
        Color::rgba(0.063, 0.725, 0.506, 1.0)
    }

    #[must_use]
    pub const fn warning(&self) -> Color {
        Color::rgba(0.961, 0.620, 0.043, 1.0)
    }

    #[must_use]
    pub const fn danger(&self) -> Color {
        Color::rgba(0.937, 0.267, 0.267, 1.0)
    }

    /// Optional radius scale helpers (`sm` / `md` / `lg` / `pill`).
    #[must_use]
    pub const fn radius_sm(&self) -> f32 {
        6.0
    }

    #[must_use]
    pub const fn radius_md(&self) -> f32 {
        10.0
    }

    #[must_use]
    pub const fn radius_lg(&self) -> f32 {
        14.0
    }

    #[must_use]
    pub const fn radius_pill(&self) -> f32 {
        999.0
    }
}

/// Pseudo-class interaction state for selector matching.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
pub enum SelectorState {
    #[default]
    Normal,
    Hover,
    Focus,
    Active,
}

/// Single focused CSS declaration block bound to a `.class` and optional `:state`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct StyleRule {
    pub class_name: String,
    pub state: SelectorState,
    pub declarations: BTreeMap<String, String>,
}

/// Focused stylesheet supporting `.class` and `.class:hover` / `:focus` / `:active` rules.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StyleSheet {
    pub rules: Vec<StyleRule>,
}

impl StyleSheet {
    /// Parses a focused subset of CSS containing `.class[:state] { key: value; }`.
    #[must_use]
    pub fn parse_css(input: &str) -> Self {
        let mut rules = Vec::new();
        for block in input.split('}') {
            let Some((selector_raw, body_raw)) = block.split_once('{') else {
                continue;
            };
            let selector = selector_raw.trim().trim_start_matches('.');
            if selector.is_empty() {
                continue;
            }
            let (class_name, state) = match selector.split_once(':') {
                Some((cls, "hover")) => (cls.trim(), SelectorState::Hover),
                Some((cls, "focus")) => (cls.trim(), SelectorState::Focus),
                Some((cls, "active")) => (cls.trim(), SelectorState::Active),
                Some((cls, _)) => (cls.trim(), SelectorState::Normal),
                None => (selector, SelectorState::Normal),
            };
            let mut declarations = BTreeMap::new();
            for stmt in body_raw.split(';') {
                if let Some((k, v)) = stmt.split_once(':') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().to_string();
                    if !key.is_empty() && !val.is_empty() {
                        declarations.insert(key, val);
                    }
                }
            }
            if !declarations.is_empty() {
                rules.push(StyleRule {
                    class_name: class_name.to_string(),
                    state,
                    declarations,
                });
            }
        }
        Self { rules }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_presets_and_seed_builders_work_cleanly() {
        let seed = Color::from_hex("#10b981").unwrap();
        let themed = ThemeTokens::from_seed(seed, ThemeMode::Dark)
            .with_button_radius(14.0)
            .with_font_size(15.0);
        assert_eq!(themed.accent, seed);
        assert_eq!(themed.button_radius, 14.0);
        assert_eq!(themed.default_font_size, 15.0);
        assert_eq!(ThemeTokens::sepia().mode, ThemeMode::Light);
        assert_eq!(ThemeTokens::high_contrast_dark().foreground, Color::WHITE);
        assert_eq!(ThemeTokens::colorblind_safe().mode, ThemeMode::Light);
        assert_eq!(Color::BLACK.relative_luminance(), 0.0);
        assert!((Color::WHITE.relative_luminance() - 1.0).abs() < 1e-5);
        assert!(Color::from_hex("#6750A4").unwrap().relative_luminance() < 0.3);
    }
}
