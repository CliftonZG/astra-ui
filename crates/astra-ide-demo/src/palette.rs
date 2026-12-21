//! IDE color palettes with syntax highlighting tokens for Dark and Light modes.

use astra_render::ColorRgba;

pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> ColorRgba {
    ColorRgba { r, g, b, a }
}

#[derive(Clone, Copy)]
pub struct StudioPalette {
    pub bg: ColorRgba,
    pub chrome: ColorRgba,
    pub panel: ColorRgba,
    pub surface: ColorRgba,
    pub border: ColorRgba,
    pub fg: ColorRgba,
    pub muted: ColorRgba,
    pub accent: ColorRgba,
    pub accent_soft: ColorRgba,
    pub selection: ColorRgba,
    pub green: ColorRgba,
    pub amber: ColorRgba,
    pub syntax_keyword: ColorRgba,
    pub syntax_string: ColorRgba,
    pub syntax_comment: ColorRgba,
    pub syntax_type: ColorRgba,
    pub syntax_number: ColorRgba,
    pub syntax_macro: ColorRgba,
}

impl StudioPalette {
    pub const fn dark() -> Self {
        Self {
            bg: rgba(0.067, 0.075, 0.094, 1.0),
            chrome: rgba(0.090, 0.102, 0.125, 1.0),
            panel: rgba(0.082, 0.092, 0.114, 1.0),
            surface: rgba(0.125, 0.141, 0.173, 1.0),
            border: rgba(0.195, 0.220, 0.270, 1.0),
            fg: rgba(0.905, 0.920, 0.950, 1.0),
            muted: rgba(0.520, 0.575, 0.660, 1.0),
            accent: rgba(0.240, 0.530, 0.970, 1.0),
            accent_soft: rgba(0.240, 0.530, 0.970, 0.17),
            selection: rgba(0.240, 0.530, 0.970, 0.26),
            green: rgba(0.250, 0.820, 0.480, 1.0),
            amber: rgba(0.940, 0.720, 0.280, 1.0),
            syntax_keyword: rgba(0.776, 0.471, 0.867, 1.0),
            syntax_string: rgba(0.596, 0.765, 0.475, 1.0),
            syntax_comment: rgba(0.420, 0.470, 0.545, 1.0),
            syntax_type: rgba(0.898, 0.753, 0.482, 1.0),
            syntax_number: rgba(0.820, 0.604, 0.400, 1.0),
            syntax_macro: rgba(0.380, 0.686, 0.937, 1.0),
        }
    }

    pub const fn light() -> Self {
        Self {
            bg: rgba(0.980, 0.982, 0.988, 1.0),
            chrome: rgba(0.945, 0.950, 0.962, 1.0),
            panel: rgba(0.958, 0.962, 0.972, 1.0),
            surface: rgba(1.000, 1.000, 1.000, 1.0),
            border: rgba(0.820, 0.840, 0.880, 1.0),
            fg: rgba(0.110, 0.130, 0.165, 1.0),
            muted: rgba(0.420, 0.465, 0.535, 1.0),
            accent: rgba(0.155, 0.470, 0.910, 1.0),
            accent_soft: rgba(0.155, 0.470, 0.910, 0.13),
            selection: rgba(0.155, 0.470, 0.910, 0.20),
            green: rgba(0.110, 0.620, 0.360, 1.0),
            amber: rgba(0.760, 0.480, 0.080, 1.0),
            syntax_keyword: rgba(0.580, 0.180, 0.680, 1.0),
            syntax_string: rgba(0.180, 0.500, 0.220, 1.0),
            syntax_comment: rgba(0.480, 0.530, 0.590, 1.0),
            syntax_type: rgba(0.660, 0.410, 0.060, 1.0),
            syntax_number: rgba(0.680, 0.330, 0.100, 1.0),
            syntax_macro: rgba(0.120, 0.420, 0.780, 1.0),
        }
    }
}
