//! Multi-row Solari split-flap departure board and illuminated elevator call panel.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;

/// A single row on a Solari split-flap departure board.
#[derive(Debug, Clone)]
pub struct SolariRow {
    pub time: String,
    pub destination: String,
    pub gate: String,
    pub status: String,
    pub status_color: Color,
}

/// Visual configuration for a multi-row Solari departure board.
#[derive(Debug, Clone)]
pub struct SolariBoardSpec {
    pub header: String,
    pub rows: Vec<SolariRow>,
}

impl Default for SolariBoardSpec {
    fn default() -> Self {
        Self {
            header: "DEPARTURES  •  TERMINAL 3".into(),
            rows: vec![
                SolariRow { time: "23:15".into(), destination: "TOKYO NRT".into(), gate: "B14".into(), status: "BOARDING".into(), status_color: Color::rgba(0.24, 0.92, 0.52, 1.0) },
                SolariRow { time: "23:40".into(), destination: "LONDON LHR".into(), gate: "A04".into(), status: "ON TIME".into(), status_color: Color::rgba(0.96, 0.80, 0.24, 1.0) },
                SolariRow { time: "00:10".into(), destination: "ZURICH ZRH".into(), gate: "C22".into(), status: "DELAYED".into(), status_color: Color::rgba(0.96, 0.34, 0.30, 1.0) },
                SolariRow { time: "00:45".into(), destination: "SEOUL ICN".into(), gate: "B09".into(), status: "ON TIME".into(), status_color: Color::rgba(0.96, 0.80, 0.24, 1.0) },
            ],
        }
    }
}

/// Paints a multi-row Solari split-flap board with hinged card seams and status indicator lamps.
pub fn paint_solari_board(ctx: &mut DrawCtx<'_>, spec: &SolariBoardSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.05, 0.06, 0.07, 1.0), 10.0);

    let pad = 10.0;
    let w = (rect.width - pad * 2.0).max(120.0);
    ctx.text(pad, 6.0, w, 14.0, &spec.header, 10.0, Color::rgba(0.96, 0.80, 0.24, 0.96));

    let row_h = 28.0;
    let gap = 5.0;
    for (i, row) in spec.rows.iter().enumerate() {
        let y = 26.0 + i as f32 * (row_h + gap);
        if y + row_h > rect.height - 4.0 {
            break;
        }
        // Split-flap card backing + center mechanical seam.
        ctx.rounded_rect(pad, y, w, row_h, 4.0, Color::rgba(0.14, 0.15, 0.18, 1.0));
        ctx.rounded_rect(pad, y + row_h * 0.5, w, row_h * 0.5, 3.0, Color::rgba(0.11, 0.12, 0.15, 1.0));
        ctx.hairline(pad, y + row_h * 0.5, pad + w, y + row_h * 0.5, Color::rgba(0.03, 0.03, 0.04, 0.9));

        ctx.text(pad + 8.0, y + 6.0, 48.0, 16.0, &row.time, 10.5, Color::rgba(0.98, 0.96, 0.90, 1.0));
        ctx.text(pad + 60.0, y + 6.0, w * 0.38, 16.0, &row.destination, 10.5, Color::rgba(0.95, 0.96, 0.98, 1.0));
        ctx.text_center(pad + w * 0.58, y + 6.0, 42.0, 16.0, &row.gate, 10.5, Color::rgba(0.98, 0.82, 0.24, 1.0));
        ctx.circle(pad + w - 82.0, y + row_h * 0.5, 3.5, row.status_color);
        ctx.text(pad + w - 74.0, y + 6.0, 70.0, 16.0, &row.status, 9.5, row.status_color);
    }
}

/// Visual configuration for an illuminated elevator floor indicator & call button panel.
#[derive(Debug, Clone)]
pub struct ElevatorPanelSpec {
    pub current_floor: i32,
    pub target_floor: i32,
    pub floors: Vec<i32>,
}

impl Default for ElevatorPanelSpec {
    fn default() -> Self {
        Self {
            current_floor: 7,
            target_floor: 12,
            floors: vec![12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1],
        }
    }
}

/// Paints a brushed-steel elevator call panel with LED floor readout, direction arrow, and backlit buttons.
pub fn paint_elevator_panel(ctx: &mut DrawCtx<'_>, spec: &ElevatorPanelSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.14, 0.15, 0.18, 1.0), 10.0);

    let pad = 10.0;
    let w = (rect.width - pad * 2.0).max(80.0);
    // Top LED floor display bezel.
    ctx.rounded_rect(pad, pad, w, 34.0, 6.0, Color::rgba(0.05, 0.06, 0.07, 1.0));
    let arrow = if spec.target_floor > spec.current_floor {
        "▲"
    } else if spec.target_floor < spec.current_floor {
        "▼"
    } else {
        "•"
    };
    ctx.text_center(pad, pad + 6.0, w, 22.0, format!("{arrow}  {:02}", spec.current_floor), 16.0, Color::rgba(1.0, 0.56, 0.18, 1.0));

    // 3x4 illuminated circular floor call buttons.
    let cols = 3usize;
    let rows = spec.floors.len().div_ceil(cols).max(1);
    let top_y = pad + 44.0;
    let grid_h = (rect.height - top_y - pad).max(60.0);
    let cw = w / cols as f32;
    let ch = grid_h / rows as f32;
    let btn_r = (cw.min(ch) * 0.36).clamp(11.0, 18.0);

    for (i, &fl) in spec.floors.iter().enumerate() {
        let r = i / cols;
        let c = i % cols;
        let cx = pad + (c as f32 + 0.5) * cw;
        let cy = top_y + (r as f32 + 0.5) * ch;
        let is_target = fl == spec.target_floor;
        let is_curr = fl == spec.current_floor;
        let ring = if is_target {
            Color::rgba(0.98, 0.68, 0.18, 1.0)
        } else if is_curr {
            Color::rgba(0.24, 0.88, 0.56, 1.0)
        } else {
            Color::rgba(0.42, 0.45, 0.52, 0.85)
        };
        ctx.circle(cx, cy, btn_r + 2.0, ring);
        ctx.circle(cx, cy, btn_r - 1.0, Color::rgba(0.20, 0.22, 0.26, 1.0));
        ctx.text_center(cx - btn_r, cy - 7.0, btn_r * 2.0, 14.0, fl.to_string(), 10.0, Color::rgba(0.96, 0.97, 0.99, 1.0));
    }
}

/// Interactive elevator call panel: click any floor button to set the target floor.
pub fn elevator_panel_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: ElevatorPanelSpec,
    mut on_call: impl FnMut(i32) + 'static,
) -> impl View {
    let floors = spec.floors.clone();
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_elevator_panel(&mut ctx, &paint_spec);
        },
        move |ev| {
            if let CanvasPointerEvent::Down { x, y, rect, .. } = ev {
                let pad = 10.0;
                let top_y = pad + 44.0;
                let w = (rect.width - pad * 2.0).max(1.0);
                let gh = (rect.height - top_y - pad).max(1.0);
                let cols = 3usize;
                let rows = floors.len().div_ceil(cols).max(1);
                if y >= top_y && x >= pad && x <= pad + w {
                    let c = (((x - pad) / w) * cols as f32).floor().clamp(0.0, (cols - 1) as f32) as usize;
                    let r = (((y - top_y) / gh) * rows as f32).floor().clamp(0.0, (rows - 1) as f32) as usize;
                    if let Some(&fl) = floors.get(r * cols + c) {
                        on_call(fl);
                    }
                }
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::transit_wayfinding::{
        paint_seat_map, paint_subway_map, SeatMapSpec, SubwayMapSpec,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn transit_wayfinding_emit_geometry() {
        let mut dl = DisplayList::default();
        let rect = Rect { x: 0.0, y: 0.0, width: 320.0, height: 180.0 };
        let mut ctx = DrawCtx::new(rect, &mut dl, None);
        paint_subway_map(&mut ctx, &SubwayMapSpec::default());
        paint_seat_map(&mut ctx, &SeatMapSpec::default());
        paint_solari_board(&mut ctx, &SolariBoardSpec::default());
        paint_elevator_panel(&mut ctx, &ElevatorPanelSpec::default());
        assert!(dl.commands.len() >= 80);
    }
}
