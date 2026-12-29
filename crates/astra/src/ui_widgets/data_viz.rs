#![forbid(unsafe_code)]
//! Opt-in pro data-visualization primitives: multi-column tables and canvas-backed charts.
//!
//! All charts render through [`canvas_view`] using backend-agnostic [`DrawCommand`] primitives
//! so they work identically across wgpu, Metal, and software renderers.

use crate::prelude::*;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_style_layout::{Color, ThemeTokens};
use std::f32::consts::{FRAC_PI_2, TAU};

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a)
}

const fn rgba(c: [f32; 4]) -> ColorRgba {
    ColorRgba {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    }
}

/// Multi-column data table with styled header row, hairline dividers, and optional zebra striping.
pub fn data_table(
    theme: &ThemeTokens,
    headers: &[&str],
    rows: &[Vec<String>],
    striped: bool,
) -> impl View {
    let col_count = rows
        .iter()
        .map(Vec::len)
        .fold(headers.len(), usize::max);
    let header_bg = with_alpha(theme.foreground, 0.05);
    let stripe_bg = with_alpha(theme.foreground, 0.03);
    let clear = Color::rgba(0.0, 0.0, 0.0, 0.0);

    let mut table_col = vstack(0.0);

    if col_count > 0 && !headers.is_empty() {
        let mut header_row = hstack(12.0);
        for idx in 0..col_count {
            let title = headers.get(idx).copied().unwrap_or("");
            header_row = header_row.push(
                container(
                    txt!("{}", title)
                        .font_size(11.0)
                        .semibold()
                        .muted(),
                )
                .flex_grow(1.0),
            );
        }
        table_col = table_col.push(
            container(header_row.align_items(CrossAlign::Center).fill_width())
                .pad_xy(12.0, 9.0)
                .background(header_bg)
                .fill_width(),
        );
        table_col = table_col.push(divider());
    }

    for (row_idx, row_cells) in rows.iter().enumerate() {
        if row_idx > 0 {
            table_col = table_col.push(divider());
        }
        let bg = if striped && row_idx % 2 == 1 {
            stripe_bg
        } else {
            clear
        };
        let mut row_stack = hstack(12.0);
        for col_idx in 0..col_count {
            let cell = row_cells.get(col_idx).map(String::as_str).unwrap_or("");
            row_stack = row_stack.push(
                container(txt!("{}", cell).font_size(12.5)).flex_grow(1.0),
            );
        }
        table_col = table_col.push(
            container(row_stack.align_items(CrossAlign::Center).fill_width())
                .pad_xy(12.0, 8.0)
                .background(bg)
                .fill_width(),
        );
    }

    container(table_col.fill_width())
        .rounded(theme.radius_md())
        .background(theme.surface)
        .border(1.0, theme.border())
        .clip()
        .fill_width()
}

fn paint_horizontal_guides(rect: Rect, steps: usize, fg: ColorRgba, dl: &mut DisplayList) {
    let guide_color = ColorRgba { a: 0.10, ..fg };
    let baseline_color = ColorRgba { a: 0.24, ..fg };
    for step in 1..steps {
        let t = step as f32 / steps as f32;
        let y = rect.y + rect.height * (1.0 - t);
        dl.push(DrawCommand::Hairline {
            x0: rect.x,
            y0: y,
            x1: rect.x + rect.width,
            y1: y,
            color: guide_color,
        });
    }
    let base_y = rect.y + rect.height;
    dl.push(DrawCommand::Hairline {
        x0: rect.x,
        y0: base_y,
        x1: rect.x + rect.width,
        y1: base_y,
        color: baseline_color,
    });
}

fn paint_bar_series(
    plot: Rect,
    label_h: f32,
    items: &[(String, f32)],
    bar_color: ColorRgba,
    label_color: ColorRgba,
    dl: &mut DisplayList,
) {
    if items.is_empty() || plot.width <= 0.0 || plot.height <= 0.0 {
        return;
    }
    let max_val = items
        .iter()
        .map(|(_, v)| if v.is_finite() { v.max(0.0) } else { 0.0 })
        .fold(0.0_f32, f32::max);
    let scale = if max_val > f32::EPSILON { max_val } else { 1.0 };
    let slot_w = plot.width / items.len() as f32;
    let bar_w = (slot_w * 0.62).max(2.0);
    let label_color = ColorRgba { a: 0.85, ..label_color };

    for (idx, (label, val)) in items.iter().enumerate() {
        let clean_val = if val.is_finite() { val.max(0.0) } else { 0.0 };
        let frac = (clean_val / scale).clamp(0.0, 1.0);
        let bar_h = if clean_val > 0.0 {
            (frac * plot.height).max(2.0)
        } else {
            0.0
        };
        let slot_x = plot.x + idx as f32 * slot_w;
        let bar_x = slot_x + (slot_w - bar_w) * 0.5;
        let bar_y = plot.y + plot.height - bar_h;
        if bar_h > 0.0 {
            let radius = 3.0_f32.min(bar_w * 0.5).min(bar_h * 0.5);
            dl.push(DrawCommand::RoundedRect {
                rect: Rect::new(bar_x, bar_y, bar_w, bar_h),
                radius,
                color: bar_color,
            });
        }
        if label_h > 0.0 && !label.is_empty() {
            dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(slot_x, plot.y + plot.height + 2.0, slot_w, label_h),
                text: label.clone(),
                font_size: 10.0,
                style: TextWeightStyle::Sans,
                align: TextAlign::Center,
                color: label_color,
            });
        }
    }
}

/// Vertical bar chart with baseline, horizontal guide hairlines, and x-axis labels via [`canvas_view`].
///
/// Uses theme-aware colors when called via [`bar_chart_themed`]; defaults to a neutral
/// foreground color derived from `bar_color` luminance when no theme is passed.
pub fn bar_chart(
    id: impl Into<String>,
    width: f32,
    height: f32,
    values: &[(&str, f32)],
    bar_color: impl Into<astra_style_layout::Color>,
) -> impl View {
    let fg = [0.5, 0.54, 0.60, 1.0];
    bar_chart_with_fg(id, width, height, values, bar_color.into().to_array(), fg)
}

/// Theme-aware vertical bar chart adapting guide hairlines and x-axis labels to light or dark themes.
pub fn bar_chart_themed(
    theme: &astra_style_layout::ThemeTokens,
    id: impl Into<String>,
    width: f32,
    height: f32,
    values: &[(&str, f32)],
    bar_color: impl Into<astra_style_layout::Color>,
) -> impl View {
    bar_chart_with_fg(
        id,
        width,
        height,
        values,
        bar_color.into().to_array(),
        theme.foreground.to_array(),
    )
}

fn bar_chart_with_fg(
    id: impl Into<String>,
    width: f32,
    height: f32,
    values: &[(&str, f32)],
    bar_color: [f32; 4],
    fg_color: [f32; 4],
) -> impl View {
    let items: Vec<(String, f32)> = values
        .iter()
        .map(|(label, val)| ((*label).to_owned(), *val))
        .collect();
    let color = rgba(bar_color);
    let fg = rgba(fg_color);
    let w = width.max(24.0);
    let h = height.max(24.0);

    canvas_view(id, w, h, move |r, dl| {
        let pad_x = 8.0_f32.min(r.width * 0.1);
        let pad_top = 8.0_f32.min(r.height * 0.15);
        let label_h = if r.height >= 44.0 && !items.is_empty() {
            16.0
        } else {
            0.0
        };
        let plot = Rect::new(
            r.x + pad_x,
            r.y + pad_top,
            (r.width - pad_x * 2.0).max(1.0),
            (r.height - pad_top - label_h - 4.0).max(1.0),
        );
        paint_horizontal_guides(plot, 4, fg, dl);
        paint_bar_series(plot, label_h, &items, color, fg, dl);
    })
}

fn map_line_points(plot: Rect, points: &[f32]) -> Vec<(f32, f32)> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for &p in points {
        if p.is_finite() {
            min_v = min_v.min(p);
            max_v = max_v.max(p);
        }
    }
    if !min_v.is_finite() || !max_v.is_finite() {
        min_v = 0.0;
        max_v = 1.0;
    } else if (max_v - min_v).abs() < f32::EPSILON {
        min_v -= 1.0;
        max_v += 1.0;
    }
    let span = max_v - min_v;
    let count = points.len();
    points
        .iter()
        .enumerate()
        .map(|(idx, &val)| {
            let v = if val.is_finite() { val } else { min_v };
            let x = if count == 1 {
                plot.x + plot.width * 0.5
            } else {
                plot.x + (idx as f32 / (count - 1) as f32) * plot.width
            };
            let t = ((v - min_v) / span).clamp(0.0, 1.0);
            let y = plot.y + plot.height * (1.0 - t);
            (x, y)
        })
        .collect()
}

/// Smooth multi-point line graph with subtle gridlines and data-point dots via [`canvas_view`].
pub fn line_chart(
    id: impl Into<String>,
    width: f32,
    height: f32,
    points: &[f32],
    stroke_color: impl Into<astra_style_layout::Color>,
) -> impl View {
    let pts: Vec<f32> = points.to_vec();
    let color = rgba(stroke_color.into().to_array());
    let w = width.max(24.0);
    let h = height.max(24.0);

    canvas_view(id, w, h, move |r, dl| {
        let pad = 10.0_f32.min(r.width * 0.15).min(r.height * 0.15);
        let plot = Rect::new(
            r.x + pad,
            r.y + pad,
            (r.width - pad * 2.0).max(1.0),
            (r.height - pad * 2.0).max(1.0),
        );
        paint_horizontal_guides(plot, 4, rgba([0.5, 0.54, 0.60, 1.0]), dl);
        let v_guide = rgba([1.0, 1.0, 1.0, 0.06]);
        for step in 1..4 {
            let x = plot.x + plot.width * (step as f32 / 4.0);
            dl.push(DrawCommand::Hairline {
                x0: x,
                y0: plot.y,
                x1: x,
                y1: plot.y + plot.height,
                color: v_guide,
            });
        }

        let coords = map_line_points(plot, &pts);
        for seg in coords.windows(2) {
            let p0 = seg[0];
            let p1 = seg[1];
            let mid_x = (p0.0 + p1.0) * 0.5;
            dl.push(DrawCommand::CubicBezier {
                p0,
                p1: (mid_x, p0.1),
                p2: (mid_x, p1.1),
                p3: p1,
                width: 2.2,
                color,
            });
        }
        let dot_ring = rgba([0.08, 0.09, 0.11, 0.90]);
        for &center in &coords {
            dl.push(DrawCommand::Circle {
                center,
                radius: 3.2,
                fill: Some(color),
                stroke: Some((1.2, dot_ring)),
            });
        }
    })
}

/// Segmented ring (donut) chart rendered via radial `Line` segments in [`canvas_view`].
pub fn donut_chart<C: Into<astra_style_layout::Color> + Copy>(
    id: impl Into<String>,
    width: f32,
    height: f32,
    slices: &[(f32, C)],
) -> impl View {
    let data: Vec<(f32, [f32; 4])> = slices
        .iter()
        .map(|&(v, c)| (v, c.into().to_array()))
        .collect();
    let w = width.max(24.0);
    let h = height.max(24.0);

    canvas_view(id, w, h, move |r, dl| {
        let cx = r.x + r.width * 0.5;
        let cy = r.y + r.height * 0.5;
        let outer_r = (r.width.min(r.height) * 0.5 - 6.0).max(6.0);
        let thickness = (outer_r * 0.28).clamp(4.0, 22.0);
        let mid_r = (outer_r - thickness * 0.5).max(2.0);

        let total: f32 = data
            .iter()
            .filter_map(|(v, _)| (v.is_finite() && *v > 0.0).then_some(*v))
            .sum();
        if total <= f32::EPSILON {
            dl.push(DrawCommand::Circle {
                center: (cx, cy),
                radius: mid_r,
                fill: None,
                stroke: Some((thickness, rgba([1.0, 1.0, 1.0, 0.10]))),
            });
            return;
        }

        let mut angle = -FRAC_PI_2;
        for &(val, col) in &data {
            if !val.is_finite() || val <= 0.0 {
                continue;
            }
            let sweep = (val / total) * TAU;
            let steps = ((sweep / TAU) * 64.0).ceil().max(2.0) as usize;
            let step_angle = sweep / steps as f32;
            let stroke = rgba(col);
            for s in 0..steps {
                let a0 = angle + s as f32 * step_angle;
                let a1 = angle + (s + 1) as f32 * step_angle;
                dl.push(DrawCommand::Line {
                    start: (cx + mid_r * a0.cos(), cy + mid_r * a0.sin()),
                    end: (cx + mid_r * a1.cos(), cy + mid_r * a1.sin()),
                    width: thickness,
                    color: stroke,
                });
            }
            angle += sweep;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AstraApp, Constraints, StyleSheet, ThemeTokens};
    use astra_render::DrawCommand;

    fn viewport() -> Constraints {
        Constraints {
            max_width: 600.0,
            max_height: 400.0,
        }
    }

    #[test]
    fn data_table_renders_headers_rows_and_striping() {
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        let rows = vec![
            vec!["alpha".into(), "running".into(), "12 ms".into()],
            vec!["beta".into(), "idle".into()],
        ];
        app.mount_and_render(
            data_table(&theme, &["Service", "Status", "Latency"], &rows, true),
            viewport(),
        );
        let dl = app.display_list();
        let hairlines = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::Hairline { .. }))
            .count();
        assert!(hairlines >= 2, "expected header and row hairline dividers");
        assert!(dl.commands.len() >= 8);
    }

    #[test]
    fn bar_chart_emits_guides_and_bars() {
        clear_canvas_painters();
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        app.mount_and_render(
            bar_chart(
                "dv_bar_test",
                260.0,
                140.0,
                &[("Q1", 12.0), ("Q2", 28.0), ("Q3", 18.0)],
                [0.24, 0.56, 0.96, 1.0],
            ),
            viewport(),
        );
        let dl = app.display_list();
        let hairlines = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::Hairline { .. }))
            .count();
        let bars = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::RoundedRect { .. }))
            .count();
        assert!(hairlines >= 4, "expected horizontal guides and baseline");
        assert!(bars >= 3, "expected one rounded bar per data point");
        clear_canvas_painters();
    }

    #[test]
    fn line_chart_emits_gridlines_curves_and_dots() {
        clear_canvas_painters();
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        app.mount_and_render(
            line_chart(
                "dv_line_test",
                260.0,
                140.0,
                &[10.0, 24.0, 18.0, 32.0],
                [0.12, 0.82, 0.54, 1.0],
            ),
            viewport(),
        );
        let dl = app.display_list();
        let curves = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::CubicBezier { .. }))
            .count();
        let dots = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::Circle { .. }))
            .count();
        let hairlines = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::Hairline { .. }))
            .count();
        assert_eq!(curves, 3);
        assert_eq!(dots, 4);
        assert!(hairlines >= 4);
        clear_canvas_painters();
    }

    #[test]
    fn donut_chart_emits_radial_line_segments() {
        clear_canvas_painters();
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        app.mount_and_render(
            donut_chart(
                "dv_donut_test",
                160.0,
                160.0,
                &[
                    (60.0, [0.24, 0.56, 0.96, 1.0]),
                    (40.0, [0.94, 0.42, 0.24, 1.0]),
                ],
            ),
            viewport(),
        );
        let dl = app.display_list();
        let segments = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::Line { .. }))
            .count();
        assert!(segments >= 32, "expected radial Line segments for donut ring");
        clear_canvas_painters();
    }
}
