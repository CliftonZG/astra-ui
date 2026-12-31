//! Contribution heatmap grid, multi-axis radar/spider chart, and parametric EQ / transfer curve editor.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::View;
use std::f32::consts::TAU;

/// GitHub-style activity heatmap matrix (`rows x cols`, values normalized `0.0..=1.0`).
#[derive(Debug, Clone)]
pub struct HeatmapGrid {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<f32>,
    pub accent: Color,
}

/// Paints a contribution heatmap matrix with 5 discrete intensity levels.
pub fn paint_heatmap_grid(ctx: &mut DrawCtx<'_>, grid: &HeatmapGrid, theme: &ThemeTokens) {
    let rect = ctx.rect;
    ctx.clear(theme.surface, 10.0);
    let rows = grid.rows.max(1);
    let cols = grid.cols.max(1);
    let pad = 10.0;
    let gap = 3.0;
    let cell_w = ((rect.width - pad * 2.0 - gap * (cols.saturating_sub(1) as f32)) / cols as f32).max(3.0);
    let cell_h = ((rect.height - pad * 2.0 - gap * (rows.saturating_sub(1) as f32)) / rows as f32).max(3.0);
    let side = cell_w.min(cell_h);

    for r in 0..rows {
        for c in 0..cols {
            let val = grid.cells.get(r * cols + c).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let col = if val <= 0.05 {
                Color::rgba(theme.foreground.r, theme.foreground.g, theme.foreground.b, 0.08)
            } else {
                let alpha = 0.22 + val * 0.78;
                Color::rgba(grid.accent.r, grid.accent.g, grid.accent.b, alpha)
            };
            let x = pad + c as f32 * (side + gap);
            let y = pad + r as f32 * (side + gap);
            ctx.rounded_rect(x, y, side, side, 2.5, col);
        }
    }
}

/// One axis of a multi-axis radar / spider chart (`value` normalized `0.0..=1.0`).
#[derive(Debug, Clone)]
pub struct RadarAxis {
    pub label: String,
    pub value: f32,
}

/// Paints a concentric spider/radar polygon chart with axis spokes and labels.
pub fn paint_radar_chart(
    ctx: &mut DrawCtx<'_>,
    axes: &[RadarAxis],
    accent: Color,
    theme: &ThemeTokens,
) {
    let rect = ctx.rect;
    ctx.clear(theme.surface, 10.0);
    if axes.len() < 3 {
        return;
    }
    let cx = rect.width * 0.5;
    let cy = rect.height * 0.5;
    let radius = (rect.width.min(rect.height) * 0.5 - 24.0).max(20.0);
    let n = axes.len();
    let web_col = Color::rgba(theme.foreground.r, theme.foreground.g, theme.foreground.b, 0.16);

    // Concentric web rings.
    for ring in 1..=4 {
        let rr = radius * (ring as f32 / 4.0);
        let mut pts = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let a = (i % n) as f32 / n as f32 * TAU - std::f32::consts::FRAC_PI_2;
            pts.push((cx + a.cos() * rr, cy + a.sin() * rr));
        }
        ctx.polyline(&pts, 1.0, web_col);
    }

    // Spokes, data polygon, and labels.
    let mut poly = Vec::with_capacity(n + 1);
    for (i, axis) in axes.iter().enumerate() {
        let a = i as f32 / n as f32 * TAU - std::f32::consts::FRAC_PI_2;
        ctx.line(cx, cy, cx + a.cos() * radius, cy + a.sin() * radius, 1.0, web_col);
        let v = axis.value.clamp(0.0, 1.0);
        poly.push((cx + a.cos() * radius * v, cy + a.sin() * radius * v));
        let lx = cx + a.cos() * (radius + 13.0) - 24.0;
        let ly = cy + a.sin() * (radius + 13.0) - 7.0;
        ctx.text(lx, ly, 48.0, 14.0, &axis.label, 10.0, theme.foreground);
    }
    if let Some(&first) = poly.first() {
        poly.push(first);
    }
    ctx.polyline(&poly, 2.5, accent);
    for &(px, py) in poly.iter().take(n) {
        ctx.circle(px, py, 3.8, accent);
    }
}

/// Control point in a normalized `[0..=1, 0..=1]` parametric EQ or transfer curve editor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveNode {
    pub x: f32,
    pub y: f32,
}

/// Paints a parametric EQ / tone transfer curve with gridlines, smooth Catmull-style polyline,
/// and draggable node handles.
pub fn paint_curve_editor(
    ctx: &mut DrawCtx<'_>,
    nodes: &[CurveNode],
    selected: Option<usize>,
    accent: Color,
    theme: &ThemeTokens,
) {
    let rect = ctx.rect;
    ctx.clear(theme.surface, 10.0);
    let pad = 14.0;
    let w = (rect.width - pad * 2.0).max(16.0);
    let h = (rect.height - pad * 2.0).max(16.0);
    let grid_col = Color::rgba(theme.foreground.r, theme.foreground.g, theme.foreground.b, 0.10);

    for step in 0..=4 {
        let f = step as f32 / 4.0;
        ctx.hairline(pad, pad + h * f, pad + w, pad + h * f, grid_col);
        ctx.hairline(pad + w * f, pad, pad + w * f, pad + h, grid_col);
    }
    if nodes.is_empty() {
        return;
    }

    let mut sorted: Vec<(usize, CurveNode)> = nodes.iter().copied().enumerate().collect();
    sorted.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    let mut curve_pts = Vec::new();
    for pair in sorted.windows(2) {
        let (p0, p1) = (pair[0].1, pair[1].1);
        for s in 0..=8 {
            let t = s as f32 / 8.0;
            // Smoothstep cosine blend for natural audio EQ bell interpolation.
            let mu = t * t * (3.0 - 2.0 * t);
            let nx = p0.x + (p1.x - p0.x) * t;
            let ny = p0.y + (p1.y - p0.y) * mu;
            curve_pts.push((pad + nx.clamp(0.0, 1.0) * w, pad + (1.0 - ny.clamp(0.0, 1.0)) * h));
        }
    }
    if curve_pts.len() >= 2 {
        ctx.polyline(&curve_pts, 2.5, accent);
    }
    for (orig_idx, n) in sorted {
        let px = pad + n.x.clamp(0.0, 1.0) * w;
        let py = pad + (1.0 - n.y.clamp(0.0, 1.0)) * h;
        let is_sel = selected == Some(orig_idx);
        if is_sel {
            ctx.circle(px, py, 9.0, Color::rgba(accent.r, accent.g, accent.b, 0.28));
        }
        ctx.circle(px, py, 5.5, accent);
        ctx.circle(px, py, 2.5, theme.surface);
    }
}

/// Interactive parametric EQ / transfer curve canvas: click or drag any node to reshape the curve.
pub fn curve_editor_view(
    id: impl Into<String>,
    size: (f32, f32),
    nodes: Vec<CurveNode>,
    selected: Option<usize>,
    accent: Color,
    theme: ThemeTokens,
    mut on_move_node: impl FnMut(usize, f32, f32) + 'static,
) -> impl View {
    let (width, height) = size;
    let hit_nodes = nodes.clone();
    let mut active_drag = selected;
    interactive_canvas_view(
        id,
        width.max(160.0),
        height.max(100.0),
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_curve_editor(&mut ctx, &nodes, selected, accent, &theme);
        },
        move |ev| {
            let pad = 14.0;
            match ev {
                CanvasPointerEvent::Down { x, y, rect } => {
                    let w = (rect.width - pad * 2.0).max(1.0);
                    let h = (rect.height - pad * 2.0).max(1.0);
                    let nx = ((x - pad) / w).clamp(0.0, 1.0);
                    let ny = (1.0 - (y - pad) / h).clamp(0.0, 1.0);
                    if let Some((idx, _)) = hit_nodes.iter().enumerate().min_by(|a, b| {
                        let da = (a.1.x - nx).hypot(a.1.y - ny);
                        let db = (b.1.x - nx).hypot(b.1.y - ny);
                        da.total_cmp(&db)
                    }) {
                        active_drag = Some(idx);
                        on_move_node(idx, nx, ny);
                    }
                }
                CanvasPointerEvent::Drag { x, y, rect, .. } => {
                    if let Some(idx) = active_drag {
                        let w = (rect.width - pad * 2.0).max(1.0);
                        let h = (rect.height - pad * 2.0).max(1.0);
                        let nx = ((x - pad) / w).clamp(0.0, 1.0);
                        let ny = (1.0 - (y - pad) / h).clamp(0.0, 1.0);
                        on_move_node(idx, nx, ny);
                    }
                }
                _ => {}
            }
        },
    )
}
