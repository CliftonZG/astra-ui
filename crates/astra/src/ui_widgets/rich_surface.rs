//! High-craft visual surface builders wrapping Astra's rich `DrawCommand` primitives.
//!
//! Provides squircle cards, top-edge specular borders, inset shadows, multi-stop Oklab
//! gradients, conic gradients, procedural film grain, vector paths, and jitter-free
//! tabular numeric readouts.

use crate::prelude::*;
use astra_render::{
    BorderEdges, ColorRgba, DisplayList, DrawCommand, FillRule, GradientStop, Rect, StrokeCap,
    StrokeJoin, VectorPath,
};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_RICH_ID: AtomicU64 = AtomicU64::new(1);

fn next_id(prefix: &str) -> String {
    let n = NEXT_RICH_ID.fetch_add(1, Ordering::Relaxed);
    format!("__rich_{prefix}_{n}")
}

fn rgba(c: [f32; 4]) -> ColorRgba {
    ColorRgba {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    }
}

/// Renders a continuous-curvature squircle surface behind `child`.
pub fn squircle_surface<C: View + 'static>(
    width: f32,
    height: f32,
    radius: f32,
    smoothing: f32,
    color: [f32; 4],
    child: C,
) -> impl View {
    let id = next_id("squircle");
    let bg = canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::SquircleRect {
            rect,
            radius,
            smoothing,
            color: rgba(color),
        });
    });
    zstack().push(bg).push(child)
}

/// Renders a polished dark-mode card with a 1px top-edge specular highlight,
/// subtle inset inner shadow, and optional anti-banding grain overlay.
#[allow(clippy::too_many_arguments)]
pub fn specular_card<C: View + 'static>(
    width: f32,
    height: f32,
    radius: f32,
    fill: [f32; 4],
    top_highlight: [f32; 4],
    border_color: [f32; 4],
    grain_intensity: f32,
    child: C,
) -> impl View {
    let id = next_id("spec_card");
    let bg = canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::SquircleRect {
            rect,
            radius,
            smoothing: 0.6,
            color: rgba(fill),
        });
        dl.push(DrawCommand::InnerShadow {
            rect,
            radius,
            blur: 6.0,
            spread: 0.0,
            offset: (0.0, 1.0),
            color: ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.06,
            },
        });
        dl.push(DrawCommand::BorderSides {
            rect,
            radius,
            edges: BorderEdges::specular(1.0, rgba(top_highlight), rgba(border_color)),
        });
        if grain_intensity > 0.0 {
            dl.push(DrawCommand::GrainOverlay {
                rect,
                radius,
                intensity: grain_intensity,
                seed: 42,
            });
        }
    });
    zstack().push(bg).push(child)
}

/// Renders a multi-stop linear gradient interpolated perceptually in Oklab space.
pub fn multi_gradient_panel(
    width: f32,
    height: f32,
    radius: f32,
    angle_deg: f32,
    stops: Vec<GradientStop>,
) -> impl View {
    let id = next_id("mgrad");
    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::MultiLinearGradient {
            rect,
            radius,
            angle_deg,
            stops: stops.clone(),
        });
    })
}

/// Renders a sweep/conic gradient surface centered inside `(width, height)`.
pub fn conic_panel(
    width: f32,
    height: f32,
    radius: f32,
    start_angle_deg: f32,
    stops: Vec<GradientStop>,
) -> impl View {
    let id = next_id("conic");
    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::ConicGradient {
            rect,
            radius,
            center: (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5),
            start_angle_deg,
            stops: stops.clone(),
        });
    })
}

/// Renders a subtle procedural film-grain overlay to suppress 8-bit gradient banding.
pub fn grain_overlay(width: f32, height: f32, radius: f32, intensity: f32, seed: u32) -> impl View {
    let id = next_id("grain");
    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::GrainOverlay {
            rect,
            radius,
            intensity,
            seed,
        });
    })
}

/// Renders a filled arbitrary [`VectorPath`] at GPU resolution.
pub fn vector_path_fill(
    width: f32,
    height: f32,
    path: VectorPath,
    fill_rule: FillRule,
    color: [f32; 4],
) -> impl View {
    let id = next_id("pfill");
    canvas_view(id, width, height, move |_rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::PathFill {
            path: path.clone(),
            fill_rule,
            color: rgba(color),
        });
    })
}

/// Renders a stroked arbitrary [`VectorPath`] with explicit cap and join styles.
pub fn vector_path_stroke(
    width: f32,
    height: f32,
    path: VectorPath,
    stroke_width: f32,
    cap: StrokeCap,
    join: StrokeJoin,
    color: [f32; 4],
) -> impl View {
    let id = next_id("pstroke");
    canvas_view(id, width, height, move |_rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::PathStroke {
            path: path.clone(),
            width: stroke_width,
            cap,
            join,
            color: rgba(color),
        });
    })
}

/// Numeric readout styled with fixed-width monospace glyphs so live counters never jitter.
pub fn tabular_text(value: impl Into<String>) -> impl View {
    text(value).mono()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::canvas_paint::{clear_canvas_painters, paint_canvas_with_registry};

    #[test]
    fn specular_card_emits_squircle_inner_shadow_border_and_grain() {
        clear_canvas_painters();
        let view = specular_card(
            240.0,
            120.0,
            16.0,
            [0.09, 0.1, 0.12, 1.0],
            [1.0, 1.0, 1.0, 0.18],
            [1.0, 1.0, 1.0, 0.06],
            0.03,
            text("Hello"),
        );
        let mut tree = astra_widgets::WidgetTree::new();
        tree.mount(view);
        let root = tree.root().unwrap();
        assert_eq!(root.children.len(), 2);
        let bg_id = root.children[0].label.as_deref().unwrap();
        let mut dl = DisplayList::new();
        assert!(paint_canvas_with_registry(
            bg_id,
            Rect::new(0.0, 0.0, 240.0, 120.0),
            None,
            &mut dl,
        ));
        assert!(dl
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::SquircleRect { .. })));
        assert!(dl
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::InnerShadow { .. })));
        assert!(dl
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::BorderSides { .. })));
        assert!(dl
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::GrainOverlay { .. })));
    }
}
