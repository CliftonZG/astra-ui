//! Declarative gradient and scroll-edge fade primitives backed by
//! [`astra_render::DrawCommand::LinearGradient`] and [`astra_render::DrawCommand::RadialGradient`].

use astra_render::{ColorRgba, DrawCommand, Rect};
use astra_widgets::{View, ViewId, ViewModifier, ViewNode};

/// Encoded gradient spec stored in a `"Gradient"` [`ViewNode`]'s `label`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum GradientKind {
    Linear {
        angle_deg: f32,
        start: [f32; 4],
        end: [f32; 4],
    },
    Radial {
        inner: [f32; 4],
        outer: [f32; 4],
    },
}

/// Declarative linear or radial gradient leaf widget.
pub struct Gradient {
    pub(crate) kind: GradientKind,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
    pub(crate) radius: f32,
}

impl Gradient {
    /// Sets the rounded corner radius in logical pixels.
    #[must_use]
    pub fn rounded(mut self, radius: f32) -> Self {
        self.radius = radius.max(0.0);
        self
    }

    fn encode_label(&self) -> String {
        match self.kind {
            GradientKind::Linear {
                angle_deg,
                start,
                end,
            } => format!(
                "L|{angle_deg:.3}|{}|{}|{}|{}|{}|{}|{}|{}",
                start[0], start[1], start[2], start[3], end[0], end[1], end[2], end[3]
            ),
            GradientKind::Radial { inner, outer } => format!(
                "R|{}|{}|{}|{}|{}|{}|{}|{}",
                inner[0], inner[1], inner[2], inner[3], outer[0], outer[1], outer[2], outer[3]
            ),
        }
    }
}

impl View for Gradient {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let label = self.encode_label();
        let modifiers = ViewModifier {
            width: self.width,
            height: self.height,
            width_fill: self.width.is_none(),
            height_fill: self.height.is_none(),
            corner_radius: (self.radius > 0.0).then_some(self.radius),
            ..ViewModifier::default()
        };
        ViewNode {
            id,
            kind: "Gradient".into(),
            label: Some(label.into()),
            spacing: 0.0,
            modifiers,
            children: Vec::new(),
        }
    }
}

/// Creates a declarative linear gradient that fills its parent container (`0°` = left→right, `90°` = top→bottom).
#[must_use]
pub fn linear_gradient_fill(angle_deg: f32, start: [f32; 4], end: [f32; 4]) -> Gradient {
    Gradient {
        kind: GradientKind::Linear {
            angle_deg,
            start,
            end,
        },
        width: None,
        height: None,
        radius: 0.0,
    }
}

/// Creates a radial glow that fills its parent container (opt-in ambient spotlight behind cards/heroes).
#[must_use]
pub fn radial_glow_fill(inner: [f32; 4], outer: [f32; 4]) -> Gradient {
    Gradient {
        kind: GradientKind::Radial { inner, outer },
        width: None,
        height: None,
        radius: 0.0,
    }
}

/// Creates a declarative rounded linear gradient (`0°` = left→right, `90°` = top→bottom).
#[must_use]
pub fn linear_gradient(
    width: f32,
    height: f32,
    angle_deg: f32,
    start: [f32; 4],
    end: [f32; 4],
) -> Gradient {
    Gradient {
        kind: GradientKind::Linear {
            angle_deg,
            start,
            end,
        },
        width: Some(width.max(0.0)),
        height: Some(height.max(0.0)),
        radius: 0.0,
    }
}

/// Creates a circular radial glow orb radiating from `inner` at center to `outer` at the edge.
/// Ideal for hero accents behind empty states (e.g. `"What are we building?"`).
#[must_use]
pub fn radial_glow(size: f32, inner: [f32; 4], outer: [f32; 4]) -> Gradient {
    let s = size.max(1.0);
    Gradient {
        kind: GradientKind::Radial { inner, outer },
        width: Some(s),
        height: Some(s),
        radius: s * 0.5,
    }
}

/// Soft top scroll-edge fade mask (`surface_bg` → transparent) to layer over a `ScrollView`.
#[must_use]
pub fn scroll_edge_fade_top(height: f32, surface_bg: [f32; 4]) -> Gradient {
    Gradient {
        kind: GradientKind::Linear {
            angle_deg: 90.0,
            start: surface_bg,
            end: [surface_bg[0], surface_bg[1], surface_bg[2], 0.0],
        },
        width: None,
        height: Some(height.max(1.0)),
        radius: 0.0,
    }
}

/// Soft bottom scroll-edge fade mask (transparent → `surface_bg`) to layer over a `ScrollView`.
#[must_use]
pub fn scroll_edge_fade_bottom(height: f32, surface_bg: [f32; 4]) -> Gradient {
    Gradient {
        kind: GradientKind::Linear {
            angle_deg: 90.0,
            start: [surface_bg[0], surface_bg[1], surface_bg[2], 0.0],
            end: surface_bg,
        },
        width: None,
        height: Some(height.max(1.0)),
        radius: 0.0,
    }
}

fn parse_f32(part: Option<&str>) -> Option<f32> {
    part?.parse::<f32>().ok().filter(|v| v.is_finite())
}

fn to_rgba(c: [f32; 4]) -> ColorRgba {
    ColorRgba {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    }
}

/// Decodes a `"Gradient"` node label into its corresponding [`DrawCommand`].
pub(crate) fn decode_gradient_command(
    label: &str,
    rect: Rect,
    radius: f32,
) -> Option<DrawCommand> {
    let mut parts = label.split('|');
    match parts.next()? {
        "L" => {
            let angle_deg = parse_f32(parts.next())?;
            let start = [
                parse_f32(parts.next())?,
                parse_f32(parts.next())?,
                parse_f32(parts.next())?,
                parse_f32(parts.next())?,
            ];
            let end = [
                parse_f32(parts.next())?,
                parse_f32(parts.next())?,
                parse_f32(parts.next())?,
                parse_f32(parts.next())?,
            ];
            Some(DrawCommand::LinearGradient {
                rect,
                radius,
                angle_deg,
                start_color: to_rgba(start),
                end_color: to_rgba(end),
            })
        }
        "R" => {
            let inner = [
                parse_f32(parts.next())?,
                parse_f32(parts.next())?,
                parse_f32(parts.next())?,
                parse_f32(parts.next())?,
            ];
            let outer = [
                parse_f32(parts.next())?,
                parse_f32(parts.next())?,
                parse_f32(parts.next())?,
                parse_f32(parts.next())?,
            ];
            let center = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
            let gradient_radius = rect.width.min(rect.height) * 0.5;
            Some(DrawCommand::RadialGradient {
                rect,
                radius,
                center,
                gradient_radius,
                inner_color: to_rgba(inner),
                outer_color: to_rgba(outer),
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_builders_roundtrip_to_draw_commands() {
        let mut next = 1;
        let lin = linear_gradient(
            120.0,
            24.0,
            90.0,
            [0.1, 0.2, 0.3, 1.0],
            [0.1, 0.2, 0.3, 0.0],
        )
        .rounded(6.0)
        .into_node(&mut next);
        let cmd = decode_gradient_command(
            lin.label.as_deref().unwrap(),
            Rect::new(0.0, 0.0, 120.0, 24.0),
            6.0,
        )
        .unwrap();
        assert!(matches!(cmd, DrawCommand::LinearGradient { .. }));

        let glow = radial_glow(48.0, [0.3, 0.5, 1.0, 0.45], [0.3, 0.5, 1.0, 0.0])
            .into_node(&mut next);
        let rcmd = decode_gradient_command(
            glow.label.as_deref().unwrap(),
            Rect::new(10.0, 10.0, 48.0, 48.0),
            24.0,
        )
        .unwrap();
        assert!(matches!(
            rcmd,
            DrawCommand::RadialGradient {
                gradient_radius,
                ..
            } if (gradient_radius - 24.0).abs() < 0.01
        ));

        let top = scroll_edge_fade_top(16.0, [0.05, 0.06, 0.08, 1.0]).into_node(&mut next);
        assert!(decode_gradient_command(
            top.label.as_deref().unwrap(),
            Rect::new(0.0, 0.0, 200.0, 16.0),
            0.0,
        )
        .is_some());

        let bot = scroll_edge_fade_bottom(16.0, [0.05, 0.06, 0.08, 1.0]).into_node(&mut next);
        assert!(decode_gradient_command(
            bot.label.as_deref().unwrap(),
            Rect::new(0.0, 0.0, 200.0, 16.0),
            0.0,
        )
        .is_some());
    }
}
