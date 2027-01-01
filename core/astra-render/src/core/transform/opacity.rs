use super::*;

impl DrawCommand {
    /// Returns a copy of this command with its color alpha multiplied by `opacity` (`0.0..=1.0`).
    #[must_use]
    pub fn scale_opacity(&self, opacity: f32) -> Self {
        let factor = opacity.clamp(0.0, 1.0);
        if (factor - 1.0).abs() < f32::EPSILON {
            return self.clone();
        }
        match self {
            Self::FillRect { rect, color } => Self::FillRect {
                rect: *rect,
                color: color.scale_alpha(factor),
            },
            Self::SquircleRect { rect, radius, smoothing, color } => Self::SquircleRect {
                rect: *rect, radius: *radius, smoothing: *smoothing, color: color.scale_alpha(factor),
            },
            Self::MultiLinearGradient { rect, radius, angle_deg, stops } => Self::MultiLinearGradient {
                rect: *rect, radius: *radius, angle_deg: *angle_deg,
                stops: stops.iter().map(|s| crate::GradientStop::new(s.offset, s.color.scale_alpha(factor))).collect(),
            },
            Self::ConicGradient { rect, radius, center, start_angle_deg, stops } => Self::ConicGradient {
                rect: *rect, radius: *radius, center: *center, start_angle_deg: *start_angle_deg,
                stops: stops.iter().map(|s| crate::GradientStop::new(s.offset, s.color.scale_alpha(factor))).collect(),
            },
            Self::BorderSides { rect, radius, edges } => Self::BorderSides {
                rect: *rect, radius: *radius,
                edges: crate::BorderEdges {
                    top: (edges.top.0, edges.top.1.scale_alpha(factor)),
                    right: (edges.right.0, edges.right.1.scale_alpha(factor)),
                    bottom: (edges.bottom.0, edges.bottom.1.scale_alpha(factor)),
                    left: (edges.left.0, edges.left.1.scale_alpha(factor)),
                },
            },
            Self::InnerShadow { rect, radius, blur, spread, offset, color } => Self::InnerShadow {
                rect: *rect, radius: *radius, blur: *blur, spread: *spread, offset: *offset, color: color.scale_alpha(factor),
            },
            Self::GrainOverlay { rect, radius, intensity, seed } => Self::GrainOverlay {
                rect: *rect, radius: *radius, intensity: *intensity * factor, seed: *seed,
            },
            Self::GradientMask { rect, radius, angle_deg, start_alpha, end_alpha } => Self::GradientMask {
                rect: *rect, radius: *radius, angle_deg: *angle_deg, start_alpha: *start_alpha * factor, end_alpha: *end_alpha * factor,
            },
            Self::PathFill { path, fill_rule, color } => Self::PathFill {
                path: path.clone(), fill_rule: *fill_rule, color: color.scale_alpha(factor),
            },
            Self::PathStroke { path, width, cap, join, color } => Self::PathStroke {
                path: path.clone(), width: *width, cap: *cap, join: *join, color: color.scale_alpha(factor),
            },
            Self::PushLayerBlend { layer_id, opacity, blend_mode } => Self::PushLayerBlend {
                layer_id: *layer_id, opacity: (*opacity * factor).clamp(0.0, 1.0), blend_mode: *blend_mode,
            },
            Self::ChamferRect { rect, cut, color } => Self::ChamferRect {
                rect: *rect,
                cut: *cut,
                color: color.scale_alpha(factor),
            },
            Self::GradientTextRun { rect, text, font_size, start_color, end_color, weight } => Self::GradientTextRun {
                rect: *rect,
                text: text.clone(),
                font_size: *font_size,
                start_color: start_color.scale_alpha(factor),
                end_color: end_color.scale_alpha(factor),
                weight: *weight,
            },
            Self::RotatedTextRun { origin, angle_deg, text, font_size, color, weight } => Self::RotatedTextRun {
                origin: *origin,
                angle_deg: *angle_deg,
                text: text.clone(),
                font_size: *font_size,
                color: color.scale_alpha(factor),
                weight: *weight,
            },
            Self::RoundedRect {
                rect,
                radius,
                color,
            } => Self::RoundedRect {
                rect: *rect,
                radius: *radius,
                color: color.scale_alpha(factor),
            },
            Self::LinearGradient {
                rect,
                radius,
                angle_deg,
                start_color,
                end_color,
            } => Self::LinearGradient {
                rect: *rect,
                radius: *radius,
                angle_deg: *angle_deg,
                start_color: start_color.scale_alpha(factor),
                end_color: end_color.scale_alpha(factor),
            },
            Self::RadialGradient {
                rect,
                radius,
                center,
                gradient_radius,
                inner_color,
                outer_color,
            } => Self::RadialGradient {
                rect: *rect,
                radius: *radius,
                center: *center,
                gradient_radius: *gradient_radius,
                inner_color: inner_color.scale_alpha(factor),
                outer_color: outer_color.scale_alpha(factor),
            },
            Self::RoundedBorder {
                rect,
                radius,
                width,
                color,
            } => Self::RoundedBorder {
                rect: *rect,
                radius: *radius,
                width: *width,
                color: color.scale_alpha(factor),
            },
            Self::BackdropSurface {
                rect,
                radius,
                material,
                policy,
            } => Self::BackdropSurface {
                rect: *rect,
                radius: *radius,
                material: scale_backdrop_material(*material, factor),
                policy: *policy,
            },
            Self::Shadow {
                rect,
                radius,
                blur,
                color,
            } => Self::Shadow {
                rect: *rect,
                radius: *radius,
                blur: *blur,
                color: color.scale_alpha(factor),
            },
            Self::Ripple {
                rect,
                radius,
                center,
                ripple_radius,
                color,
            } => Self::Ripple {
                rect: *rect,
                radius: *radius,
                center: *center,
                ripple_radius: *ripple_radius,
                color: color.scale_alpha(factor),
            },
            Self::StrokeRect { rect, width, color } => Self::StrokeRect {
                rect: *rect,
                width: *width,
                color: color.scale_alpha(factor),
            },
            Self::Hairline {
                x0,
                y0,
                x1,
                y1,
                color,
            } => Self::Hairline {
                x0: *x0,
                y0: *y0,
                x1: *x1,
                y1: *y1,
                color: color.scale_alpha(factor),
            },
            Self::Line { start, end, width, color } => Self::Line {
                start: *start,
                end: *end,
                width: *width,
                color: color.scale_alpha(factor),
            },
            Self::CubicBezier { p0, p1, p2, p3, width, color } => Self::CubicBezier {
                p0: *p0,
                p1: *p1,
                p2: *p2,
                p3: *p3,
                width: *width,
                color: color.scale_alpha(factor),
            },
            Self::Circle { center, radius, fill, stroke } => Self::Circle {
                center: *center,
                radius: *radius,
                fill: fill.map(|c| c.scale_alpha(factor)),
                stroke: stroke.map(|(w, c)| (w, c.scale_alpha(factor))),
            },
            Self::GlyphRun { origin, run, color } => Self::GlyphRun {
                origin: *origin,
                run: run.clone(),
                color: color.scale_alpha(factor),
            },
            Self::TextRun {
                origin,
                text,
                font_size,
                color,
            } => Self::TextRun {
                origin: *origin,
                text: text.clone(),
                font_size: *font_size,
                color: color.scale_alpha(factor),
            },
            Self::StyledTextRun {
                origin,
                text,
                font_size,
                style,
                color,
            } => Self::StyledTextRun {
                origin: *origin,
                text: text.clone(),
                font_size: *font_size,
                style: *style,
                color: color.scale_alpha(factor),
            },
            Self::AlignedTextRun {
                rect,
                text,
                font_size,
                style,
                align,
                color,
            } => Self::AlignedTextRun {
                rect: *rect,
                text: text.clone(),
                font_size: *font_size,
                style: *style,
                align: *align,
                color: color.scale_alpha(factor),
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
                rect: *rect,
                text: text.clone(),
                font_size: *font_size,
                style: *style,
                align: *align,
                letter_spacing: *letter_spacing,
                color: color.scale_alpha(factor),
            },
            Self::RichTextRun {
                origin,
                text,
                font_size,
                default_style,
                default_color,
                spans,
            } => Self::RichTextRun {
                origin: *origin,
                text: text.clone(),
                font_size: *font_size,
                default_style: *default_style,
                default_color: default_color.scale_alpha(factor),
                spans: spans.iter().map(|s| s.scale_opacity(factor)).collect(),
            },
            Self::Icon { rect, name, color } => Self::Icon {
                rect: *rect,
                name: name.clone(),
                color: color.scale_alpha(factor),
            },
            Self::RoundedImage {
                rect,
                radius,
                texture_id,
                tint,
            } => Self::RoundedImage {
                rect: *rect,
                radius: *radius,
                texture_id: *texture_id,
                tint: tint.scale_alpha(factor),
            },
            Self::VideoSurface {
                rect,
                radius,
                surface_id,
                fit,
                opacity,
            } => Self::VideoSurface {
                rect: *rect,
                radius: *radius,
                surface_id: *surface_id,
                fit: *fit,
                opacity: (*opacity * factor).clamp(0.0, 1.0),
            },
            Self::PushLayer { layer_id, opacity } => Self::PushLayer {
                layer_id: *layer_id,
                opacity: (*opacity * factor).clamp(0.0, 1.0),
            },
            Self::ImageBlit { .. } | Self::PushClip { .. } | Self::PopClip | Self::PopLayer => {
                self.clone()
            }
        }
    }
}

fn scale_backdrop_material(material: BackdropMaterial, factor: f32) -> BackdropMaterial {
    match material {
        BackdropMaterial::Solid { color } => BackdropMaterial::Solid {
            color: color.scale_alpha(factor),
        },
        BackdropMaterial::Tinted { tint, opacity } => BackdropMaterial::Tinted {
            tint,
            opacity: (opacity * factor).clamp(0.0, 1.0),
        },
        BackdropMaterial::Frosted {
            tint,
            blur_radius,
            saturation,
            rim_light,
        } => BackdropMaterial::Frosted {
            tint: tint.scale_alpha(factor),
            blur_radius,
            saturation,
            rim_light,
        },
        BackdropMaterial::LiquidGlass {
            tint,
            blur_radius,
            refraction,
            dispersion,
            rim_light,
            thickness,
            saturation,
        } => BackdropMaterial::LiquidGlass {
            tint: tint.scale_alpha(factor),
            blur_radius,
            refraction,
            dispersion,
            rim_light,
            thickness,
            saturation,
        },
        BackdropMaterial::CustomShader {
            shader_id,
            tint,
            sample_radius,
            params,
        } => BackdropMaterial::CustomShader {
            shader_id,
            tint: tint.scale_alpha(factor),
            sample_radius,
            params,
        },
    }
}
