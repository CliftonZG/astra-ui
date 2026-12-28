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
}

impl From<[f32; 4]> for Color {
    fn from([r, g, b, a]: [f32; 4]) -> Self {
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
