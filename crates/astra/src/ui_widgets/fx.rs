//! Opt-in rich graphic primitives inspired by studio editorial & sci-fi interfaces.
//! Implemented via `DrawCommand` / `canvas_view` so they render on wgpu, Metal, and software.

use crate::prelude::*;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextWeightStyle};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FX_ID: AtomicU64 = AtomicU64::new(1);

fn next_fx_id(prefix: &str) -> String {
    let n = NEXT_FX_ID.fetch_add(1, Ordering::Relaxed);
    format!("__fx_{prefix}_{n}")
}

fn rgba(c: [f32; 4]) -> ColorRgba {
    ColorRgba {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    }
}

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

/// Renders a 45-degree chamfered surface card behind `child` using [`DrawCommand::ChamferRect`].
///
/// When `border[3] > 0.0`, paints an outer chamfered border and insets the fill by `1.0` logical px.
pub fn chamfer_card(
    cut: f32,
    bg: [f32; 4],
    border: [f32; 4],
    child: impl View + 'static,
) -> impl View {
    let cut = cut.max(0.0);
    let bg_col = rgba(bg);
    let border_col = rgba(border);
    zstack()
        .push(
            canvas_view(next_fx_id("chamfer"), 0.0, 0.0, move |rect: Rect, dl: &mut DisplayList| {
                if border_col.a > 0.0 && rect.width > 2.0 && rect.height > 2.0 {
                    dl.push(DrawCommand::ChamferRect {
                        rect,
                        cut,
                        color: border_col,
                    });
                    dl.push(DrawCommand::ChamferRect {
                        rect: Rect::new(
                            rect.x + 1.0,
                            rect.y + 1.0,
                            (rect.width - 2.0).max(0.0),
                            (rect.height - 2.0).max(0.0),
                        ),
                        cut: (cut - 1.0).max(0.0),
                        color: bg_col,
                    });
                } else {
                    dl.push(DrawCommand::ChamferRect {
                        rect,
                        cut,
                        color: bg_col,
                    });
                }
            })
            .fill_width()
            .fill_height(),
        )
        .push(child)
}

/// Renders a display text run tinted with a horizontal two-stop gradient via [`DrawCommand::GradientTextRun`].
pub fn gradient_text(
    text: impl Into<String>,
    font_size: f32,
    start_color: [f32; 4],
    end_color: [f32; 4],
) -> impl View {
    let text = text.into();
    let font_size = font_size.max(8.0);
    let width = (text.chars().count() as f32 * font_size * 0.60).max(font_size);
    let height = (font_size * 1.32).ceil();
    let c0 = rgba(start_color);
    let c1 = rgba(end_color);
    canvas_view(next_fx_id("grad_text"), width, height, move |rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::GradientTextRun {
            rect,
            text: text.clone(),
            font_size,
            start_color: c0,
            end_color: c1,
            weight: TextWeightStyle::SansBold,
        });
    })
}

/// Renders a rotated label (e.g. `-90.0` for vertical micro-labels) via [`DrawCommand::RotatedTextRun`].
pub fn rotated_label(
    text: impl Into<String>,
    font_size: f32,
    angle_deg: f32,
    color: [f32; 4],
) -> impl View {
    let text = text.into();
    let font_size = font_size.max(8.0);
    let raw_w = (text.chars().count() as f32 * font_size * 0.60).max(font_size);
    let raw_h = (font_size * 1.32).ceil();
    let rad = angle_deg.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let box_w = (raw_w * cos_a.abs() + raw_h * sin_a.abs()).ceil().max(font_size);
    let box_h = (raw_w * sin_a.abs() + raw_h * cos_a.abs()).ceil().max(font_size);
    let corners = [(0.0, 0.0), (raw_w, 0.0), (raw_w, raw_h), (0.0, raw_h)];
    let (mut min_x, mut min_y) = (f32::INFINITY, f32::INFINITY);
    for (lx, ly) in corners {
        min_x = min_x.min(lx * cos_a - ly * sin_a);
        min_y = min_y.min(lx * sin_a + ly * cos_a);
    }
    let col = rgba(color);
    canvas_view(next_fx_id("rot_label"), box_w, box_h, move |rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::RotatedTextRun {
            origin: [rect.x - min_x, rect.y - min_y],
            angle_deg,
            text: text.clone(),
            font_size,
            color: col,
            weight: TextWeightStyle::SansMedium,
        });
    })
}

/// Renders an animated skeleton/loading shimmer bar using a base rounded rect and sweeping highlight gradient.
pub fn shimmer_bar(
    id: impl Into<String>,
    width: f32,
    height: f32,
    elapsed_secs: f32,
    base_color: [f32; 4],
    highlight_color: [f32; 4],
) -> impl View {
    let width = width.max(1.0);
    let height = height.max(1.0);
    let base = rgba(base_color);
    let hi = rgba(highlight_color);
    let clear = ColorRgba {
        r: hi.r,
        g: hi.g,
        b: hi.b,
        a: 0.0,
    };
    let phase = if elapsed_secs.is_finite() {
        (elapsed_secs * 0.75).rem_euclid(1.0)
    } else {
        0.0
    };
    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        let radius = (rect.height * 0.5).min(6.0);
        dl.push(DrawCommand::RoundedRect {
            rect,
            radius,
            color: base,
        });
        let band_w = (rect.width * 0.35).clamp(24.0, rect.width.max(24.0));
        let band_x = rect.x - band_w + phase * (rect.width + band_w);
        let half_w = band_w * 0.5;
        dl.push(DrawCommand::LinearGradient {
            rect: Rect::new(band_x, rect.y, half_w, rect.height),
            radius: 0.0,
            angle_deg: 0.0,
            start_color: clear,
            end_color: hi,
        });
        dl.push(DrawCommand::LinearGradient {
            rect: Rect::new(band_x + half_w, rect.y, half_w, rect.height),
            radius: 0.0,
            angle_deg: 0.0,
            start_color: hi,
            end_color: clear,
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AstraApp, Constraints, StyleSheet, ThemeTokens};

    fn mount<V: View>(build: impl FnOnce() -> V) -> DisplayList {
        clear_canvas_painters();
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let mut next_id = 1;
        let node = build().into_node(&mut next_id);
        app.mount_view_node(
            node,
            Constraints {
                max_width: 400.0,
                max_height: 300.0,
            },
        );
        let dl = app.last_display_list.clone();
        clear_canvas_painters();
        dl
    }

    #[test]
    fn chamfer_card_emits_chamfer_rects_with_and_without_border() {
        let dl_bordered = mount(|| {
            chamfer_card(
                10.0,
                [0.1, 0.1, 0.14, 1.0],
                [0.4, 0.8, 1.0, 0.6],
                container(txt!("Spec")).pad(12.0),
            )
        });
        let chamfers: Vec<_> = dl_bordered
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::ChamferRect { .. }))
            .collect();
        assert_eq!(chamfers.len(), 2);

        let dl_plain = mount(|| {
            chamfer_card(
                8.0,
                [0.1, 0.1, 0.14, 1.0],
                [0.0, 0.0, 0.0, 0.0],
                container(txt!("Plain")).pad(12.0),
            )
        });
        let plain_chamfers = dl_plain
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::ChamferRect { .. }))
            .count();
        assert_eq!(plain_chamfers, 1);
    }

    #[test]
    fn gradient_text_and_rotated_label_emit_rich_text_commands() {
        let dl = mount(|| {
            vstack(8.0)
                .push(gradient_text("ASTRA", 28.0, [0.2, 0.8, 1.0, 1.0], [0.9, 0.3, 1.0, 1.0]))
                .push(rotated_label("SEC-01", 11.0, -90.0, [0.7, 0.7, 0.7, 1.0]))
        });
        assert!(dl.commands.iter().any(|c| matches!(
            c,
            DrawCommand::GradientTextRun { text, font_size, .. }
                if text == "ASTRA" && (*font_size - 28.0).abs() < 0.01
        )));
        assert!(dl.commands.iter().any(|c| matches!(
            c,
            DrawCommand::RotatedTextRun { text, angle_deg, .. }
                if text == "SEC-01" && (*angle_deg - (-90.0)).abs() < 0.01
        )));
    }

    #[test]
    fn shimmer_bar_sweeps_highlight_across_time() {
        let dl_a = mount(|| {
            shimmer_bar(
                "shimmer_a",
                200.0,
                14.0,
                0.0,
                [0.15, 0.16, 0.2, 1.0],
                [0.4, 0.45, 0.55, 0.5],
            )
        });
        let dl_b = mount(|| {
            shimmer_bar(
                "shimmer_b",
                200.0,
                14.0,
                0.5,
                [0.15, 0.16, 0.2, 1.0],
                [0.4, 0.45, 0.55, 0.5],
            )
        });
        let first_grad_x = |dl: &DisplayList| {
            dl.commands.iter().find_map(|c| match c {
                DrawCommand::LinearGradient { rect, .. } => Some(rect.x),
                _ => None,
            })
        };
        let x0 = first_grad_x(&dl_a).expect("shimmer gradient at t=0");
        let x1 = first_grad_x(&dl_b).expect("shimmer gradient at t=0.5");
        assert!(x1 > x0, "expected shimmer highlight to advance: {x0} -> {x1}");
    }

    #[test]
    fn letter_spacing_modifier_adjusts_layout_and_emits_tracked_text_run() {
        let mut next_id = 1;
        let normal_node = txt!("TRACKING").font_size(14.0).into_node(&mut next_id);
        let wide_node = txt!("TRACKING")
            .font_size(14.0)
            .letter_spacing(3.0)
            .into_node(&mut next_id);
        let tight_node = txt!("TRACKING")
            .font_size(14.0)
            .letter_spacing(-1.0)
            .into_node(&mut next_id);

        let (w_norm, _) = crate::measure::measure_view_node(&normal_node);
        let (w_wide, _) = crate::measure::measure_view_node(&wide_node);
        let (w_tight, _) = crate::measure::measure_view_node(&tight_node);
        assert!(w_wide > w_norm + 20.0);
        assert!(w_tight < w_norm - 6.0);

        let dl_wide = mount(|| txt!("TRACKING").font_size(14.0).letter_spacing(2.5));
        assert!(dl_wide.commands.iter().any(|c| matches!(
            c,
            DrawCommand::TrackedTextRun { text, letter_spacing, .. }
                if text == "TRACKING" && (*letter_spacing - 2.5).abs() < 1e-4
        )));

        let dl_zero = mount(|| txt!("NORMAL").font_size(14.0).letter_spacing(0.0));
        assert!(dl_zero.commands.iter().any(|c| matches!(
            c,
            DrawCommand::AlignedTextRun { text, .. } if text == "NORMAL"
        )));
    }
}
