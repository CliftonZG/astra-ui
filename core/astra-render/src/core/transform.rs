//! 2D transforms and display-list translation / opacity helpers.

use crate::display_list::{DisplayList, DrawCommand};
use crate::effects::BackdropMaterial;
use serde::{Deserialize, Serialize};

/// 2D affine translation and scale transform applied to a [`crate::PaintNode`] subtree.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transform2D {
    /// Translation offset `(dx, dy)` in logical screen pixels.
    pub translate: (f32, f32),
    /// Scale factors `(sx, sy)` around the local origin.
    pub scale: (f32, f32),
}

impl Default for Transform2D {
    fn default() -> Self {
        Self {
            translate: (0.0, 0.0),
            scale: (1.0, 1.0),
        }
    }
}

impl Transform2D {
    /// Identity transform with zero translation and unit scale.
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            translate: (0.0, 0.0),
            scale: (1.0, 1.0),
        }
    }

    /// Creates a pure translation transform.
    #[must_use]
    pub const fn from_translation(dx: f32, dy: f32) -> Self {
        Self {
            translate: (dx, dy),
            scale: (1.0, 1.0),
        }
    }
}

impl DrawCommand {
    /// Returns a copy of this command translated by `(dx, dy)` logical pixels.
    #[must_use]
    pub fn translate(&self, dx: f32, dy: f32) -> Self {
        if dx == 0.0 && dy == 0.0 {
            return self.clone();
        }
        match self {
            Self::FillRect { rect, color } => Self::FillRect { rect: rect.translate(dx, dy), color: *color },
            Self::RoundedRect { rect, radius, color } => Self::RoundedRect { rect: rect.translate(dx, dy), radius: *radius, color: *color },
            Self::LinearGradient { rect, radius, angle_deg, start_color, end_color } => Self::LinearGradient {
                rect: rect.translate(dx, dy), radius: *radius, angle_deg: *angle_deg,
                start_color: *start_color, end_color: *end_color,
            },
            Self::RadialGradient { rect, radius, center: (cx, cy), gradient_radius, inner_color, outer_color } => Self::RadialGradient {
                rect: rect.translate(dx, dy), radius: *radius, center: (*cx + dx, *cy + dy),
                gradient_radius: *gradient_radius, inner_color: *inner_color, outer_color: *outer_color,
            },
            Self::RoundedBorder { rect, radius, width, color } => Self::RoundedBorder {
                rect: rect.translate(dx, dy), radius: *radius, width: *width, color: *color,
            },
            Self::BackdropSurface { rect, radius, material, policy } => Self::BackdropSurface {
                rect: rect.translate(dx, dy), radius: *radius, material: *material, policy: *policy,
            },
            Self::Shadow { rect, radius, blur, color } => Self::Shadow {
                rect: rect.translate(dx, dy), radius: *radius, blur: *blur, color: *color,
            },
            Self::SquircleRect { rect, radius, smoothing, color } => Self::SquircleRect {
                rect: rect.translate(dx, dy), radius: *radius, smoothing: *smoothing, color: *color,
            },
            Self::MultiLinearGradient { rect, radius, angle_deg, stops } => Self::MultiLinearGradient {
                rect: rect.translate(dx, dy), radius: *radius, angle_deg: *angle_deg, stops: stops.clone(),
            },
            Self::ConicGradient { rect, radius, center: (cx, cy), start_angle_deg, stops } => Self::ConicGradient {
                rect: rect.translate(dx, dy), radius: *radius, center: (*cx + dx, *cy + dy), start_angle_deg: *start_angle_deg, stops: stops.clone(),
            },
            Self::BorderSides { rect, radius, edges } => Self::BorderSides {
                rect: rect.translate(dx, dy), radius: *radius, edges: *edges,
            },
            Self::InnerShadow { rect, radius, blur, spread, offset, color } => Self::InnerShadow {
                rect: rect.translate(dx, dy), radius: *radius, blur: *blur, spread: *spread, offset: *offset, color: *color,
            },
            Self::GrainOverlay { rect, radius, intensity, seed } => Self::GrainOverlay {
                rect: rect.translate(dx, dy), radius: *radius, intensity: *intensity, seed: *seed,
            },
            Self::GradientMask { rect, radius, angle_deg, start_alpha, end_alpha } => Self::GradientMask {
                rect: rect.translate(dx, dy), radius: *radius, angle_deg: *angle_deg, start_alpha: *start_alpha, end_alpha: *end_alpha,
            },
            Self::PathFill { path, fill_rule, color } => Self::PathFill {
                path: crate::surface_fx::translate_path(path, dx, dy), fill_rule: *fill_rule, color: *color,
            },
            Self::PathStroke { path, width, cap, join, color } => Self::PathStroke {
                path: crate::surface_fx::translate_path(path, dx, dy), width: *width, cap: *cap, join: *join, color: *color,
            },
            Self::PushLayerBlend { layer_id, opacity, blend_mode } => Self::PushLayerBlend {
                layer_id: *layer_id, opacity: *opacity, blend_mode: *blend_mode,
            },
            Self::ChamferRect { rect, cut, color } => Self::ChamferRect {
                rect: rect.translate(dx, dy), cut: *cut, color: *color,
            },
            Self::GradientTextRun { rect, text, font_size, start_color, end_color, weight } => Self::GradientTextRun {
                rect: rect.translate(dx, dy), text: text.clone(), font_size: *font_size,
                start_color: *start_color, end_color: *end_color, weight: *weight,
            },
            Self::RotatedTextRun { origin, angle_deg, text, font_size, color, weight } => Self::RotatedTextRun {
                origin: [origin[0] + dx, origin[1] + dy], angle_deg: *angle_deg,
                text: text.clone(), font_size: *font_size, color: *color, weight: *weight,
            },
            Self::Ripple { rect, radius, center: (cx, cy), ripple_radius, color } => Self::Ripple {
                rect: rect.translate(dx, dy), radius: *radius, center: (*cx + dx, *cy + dy),
                ripple_radius: *ripple_radius, color: *color,
            },
            Self::StrokeRect { rect, width, color } => Self::StrokeRect {
                rect: rect.translate(dx, dy), width: *width, color: *color,
            },
            Self::Hairline { x0, y0, x1, y1, color } => Self::Hairline {
                x0: *x0 + dx, y0: *y0 + dy, x1: *x1 + dx, y1: *y1 + dy, color: *color,
            },
            Self::Line { start, end, width, color } => Self::Line {
                start: (start.0 + dx, start.1 + dy),
                end: (end.0 + dx, end.1 + dy),
                width: *width,
                color: *color,
            },
            Self::CubicBezier { p0, p1, p2, p3, width, color } => Self::CubicBezier {
                p0: (p0.0 + dx, p0.1 + dy),
                p1: (p1.0 + dx, p1.1 + dy),
                p2: (p2.0 + dx, p2.1 + dy),
                p3: (p3.0 + dx, p3.1 + dy),
                width: *width,
                color: *color,
            },
            Self::Circle { center, radius, fill, stroke } => Self::Circle {
                center: (center.0 + dx, center.1 + dy),
                radius: *radius,
                fill: *fill,
                stroke: *stroke,
            },
            Self::GlyphRun { origin, run, color } => Self::GlyphRun {
                origin: (origin.0 + dx, origin.1 + dy),
                run: run.clone(),
                color: *color,
            },
            Self::TextRun {
                origin: (ox, oy),
                text,
                font_size,
                color,
            } => Self::TextRun {
                origin: (*ox + dx, *oy + dy),
                text: text.clone(),
                font_size: *font_size,
                color: *color,
            },
            Self::StyledTextRun {
                origin: (ox, oy),
                text,
                font_size,
                style,
                color,
            } => Self::StyledTextRun {
                origin: (*ox + dx, *oy + dy),
                text: text.clone(),
                font_size: *font_size,
                style: *style,
                color: *color,
            },
            Self::AlignedTextRun {
                rect,
                text,
                font_size,
                style,
                align,
                color,
            } => Self::AlignedTextRun {
                rect: rect.translate(dx, dy),
                text: text.clone(),
                font_size: *font_size,
                style: *style,
                align: *align,
                color: *color,
            },
            Self::TrackedTextRun {
                rect,
                text,
                font_size,
                style,
                align,
                letter_spacing,
                color,
            } => Self::TrackedTextRun {
                rect: rect.translate(dx, dy),
                text: text.clone(),
                font_size: *font_size,
                style: *style,
                align: *align,
                letter_spacing: *letter_spacing,
                color: *color,
            },
            Self::RichTextRun {
                origin: (ox, oy),
                text,
                font_size,
                default_style,
                default_color,
                spans,
            } => Self::RichTextRun {
                origin: (*ox + dx, *oy + dy),
                text: text.clone(),
                font_size: *font_size,
                default_style: *default_style,
                default_color: *default_color,
                spans: spans.clone(),
            },
            Self::Icon { rect, name, color } => Self::Icon {
                rect: rect.translate(dx, dy),
                name: name.clone(),
                color: *color,
            },
            Self::ImageBlit { rect, texture_id } => Self::ImageBlit {
                rect: rect.translate(dx, dy),
                texture_id: *texture_id,
            },
            Self::RoundedImage {
                rect,
                radius,
                texture_id,
                tint,
            } => Self::RoundedImage {
                rect: rect.translate(dx, dy),
                radius: *radius,
                texture_id: *texture_id,
                tint: *tint,
            },
            Self::VideoSurface {
                rect,
                radius,
                surface_id,
                fit,
                opacity,
            } => Self::VideoSurface {
                rect: rect.translate(dx, dy),
                radius: *radius,
                surface_id: *surface_id,
                fit: *fit,
                opacity: *opacity,
            },
            Self::PushClip { rect } => Self::PushClip {
                rect: rect.translate(dx, dy),
            },
            Self::PopClip | Self::PushLayer { .. } | Self::PopLayer => self.clone(),
        }
    }
}

mod opacity;

impl DisplayList {
    /// Returns a new [`DisplayList`] with all command geometries translated by `(dx, dy)`.
    #[must_use]
    pub fn translate(&self, dx: f32, dy: f32) -> Self {
        if dx == 0.0 && dy == 0.0 {
            return self.clone();
        }
        Self {
            commands: self
                .commands
                .iter()
                .map(|cmd| cmd.translate(dx, dy))
                .collect(),
        }
    }
}
