//! Opt-in rich graphic primitives inspired by studio editorial & sci-fi interfaces.
//! Implemented via `DrawCommand` / `canvas_view` so they render on wgpu, Metal, and software.

use crate::prelude::*;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};

/// Renders a subtle repeating dot-matrix (halftone) pattern across a fixed `(width, height)` rect.
pub fn dot_matrix_bg(
    id: impl Into<String>,
    width: f32,
    height: f32,
    spacing: f32,
    dot_radius: f32,
    color: [f32; 4],
) -> impl View {
    let spacing = spacing.max(6.0);
    let r = dot_radius.max(0.5);
    let c = ColorRgba {
        r: color[0],
        g: color[1],
        b: color[2],
        a: color[3],
    };
    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        let mut y = rect.y + spacing * 0.5;
        while y < rect.y + rect.height {
            let mut x = rect.x + spacing * 0.5;
            while x < rect.x + rect.width {
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(x - r, y - r, r * 2.0, r * 2.0),
                    radius: r,
                    color: c,
                });
                x += spacing;
            }
            y += spacing;
        }
    })
}

/// Renders an architectural hairline grid pattern across a fixed `(width, height)` rect.
pub fn arch_grid_bg(
    id: impl Into<String>,
    width: f32,
    height: f32,
    spacing: f32,
    color: [f32; 4],
) -> impl View {
    let spacing = spacing.max(8.0);
    let c = ColorRgba {
        r: color[0],
        g: color[1],
        b: color[2],
        a: color[3],
    };
    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        let mut x = rect.x;
        while x <= rect.x + rect.width {
            dl.push(DrawCommand::Hairline {
                x0: x,
                y0: rect.y,
                x1: x,
                y1: rect.y + rect.height,
                color: c,
            });
            x += spacing;
        }
        let mut y = rect.y;
        while y <= rect.y + rect.height {
            dl.push(DrawCommand::Hairline {
                x0: rect.x,
                y0: y,
                x1: rect.x + rect.width,
                y1: y,
                color: c,
            });
            y += spacing;
        }
    })
}

/// Renders a crisp technical slash-tick divider (`///`) using `Hairline` strokes.
pub fn slash_ticks(
    id: impl Into<String>,
    count: usize,
    height: f32,
    color: [f32; 4],
) -> impl View {
    let count = count.max(1);
    let step = 8.0_f32;
    let slant = 5.0_f32;
    let width = count as f32 * step + slant;
    let c = ColorRgba {
        r: color[0],
        g: color[1],
        b: color[2],
        a: color[3],
    };
    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        for i in 0..count {
            let x = rect.x + i as f32 * step;
            dl.push(DrawCommand::Hairline {
                x0: x + slant,
                y0: rect.y,
                x1: x,
                y1: rect.y + rect.height,
                color: c,
            });
        }
    })
}
