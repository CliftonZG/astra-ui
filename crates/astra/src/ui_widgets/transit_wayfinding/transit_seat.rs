//! Subway / metro schematic line map and cinema / venue seat-map selector.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;

/// Visual configuration for a 2-line 45°-angled schematic subway / pipeline map.
#[derive(Debug, Clone)]
pub struct SubwayMapSpec {
    /// Active station index along the primary line (`0..=4`).
    pub active_station: usize,
    pub stations: Vec<String>,
}

impl Default for SubwayMapSpec {
    fn default() -> Self {
        Self {
            active_station: 2,
            stations: vec![
                "HARBOUR".into(),
                "CIVIC".into(),
                "CENTRAL".into(),
                "TECH PARK".into(),
                "AIRPORT".into(),
            ],
        }
    }
}

/// Paints a colored schematic metro map with 45° bends, interchange ring, and live train marker.
pub fn paint_subway_map(ctx: &mut DrawCtx<'_>, spec: &SubwayMapSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 10.0);

    let w = rect.width;
    let h = rect.height;
    let y_mid = h * 0.50;
    let y_top = h * 0.28;
    let y_bot = h * 0.72;

    // Primary Red Line (horizontal with 45° rise at the end).
    let red_pts = [
        (w * 0.10, y_mid),
        (w * 0.30, y_mid),
        (w * 0.50, y_mid),
        (w * 0.70, y_mid),
        (w * 0.88, y_top),
    ];
    // Secondary Blue Line crossing at CENTRAL (station 2).
    let blue_pts = [
        (w * 0.26, y_top),
        (w * 0.50, y_mid),
        (w * 0.74, y_bot),
    ];
    ctx.polyline(&blue_pts, 6.0, Color::rgba(0.22, 0.58, 0.96, 0.90));
    ctx.polyline(&red_pts, 6.0, Color::rgba(0.92, 0.24, 0.26, 0.96));

    // Secondary line end-cap stations.
    for &(bx, by) in &[blue_pts[0], blue_pts[2]] {
        ctx.circle(bx, by, 6.5, Color::rgba(0.95, 0.97, 1.0, 1.0));
        ctx.circle(bx, by, 3.5, Color::rgba(0.22, 0.58, 0.96, 1.0));
    }

    // Primary stations + interchange hub + active train pulse.
    let active = spec.active_station.min(red_pts.len() - 1);
    for (i, &(sx, sy)) in red_pts.iter().enumerate() {
        let is_hub = i == 2;
        let is_active = i == active;
        if is_active {
            ctx.circle(sx, sy, 13.0, Color::rgba(0.98, 0.78, 0.20, 0.32));
        }
        ctx.circle(sx, sy, if is_hub { 9.5 } else { 7.0 }, Color::rgba(0.96, 0.97, 0.99, 1.0));
        ctx.circle(
            sx,
            sy,
            if is_hub { 5.0 } else { 3.5 },
            if is_active { Color::rgba(0.98, 0.78, 0.20, 1.0) } else { Color::rgba(0.10, 0.12, 0.16, 1.0) },
        );
        if let Some(name) = spec.stations.get(i) {
            let ly = if i == 4 { sy + 12.0 } else if i % 2 == 0 { sy - 24.0 } else { sy + 14.0 };
            ctx.text_center(sx - 44.0, ly, 88.0, 13.0, name, 8.5, Color::rgba(0.90, 0.93, 0.97, 0.95));
        }
    }

    ctx.text(10.0, 6.0, w - 20.0, 13.0, "METRO LINE MAP  (CLICK STATION)", 9.0, Color::rgba(0.76, 0.80, 0.86, 0.9));
}

/// Interactive subway map: click along the line or scroll to move the active train marker.
pub fn subway_map_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: SubwayMapSpec,
    mut on_station: impl FnMut(usize) + 'static,
) -> impl View {
    let count = spec.stations.len().clamp(1, 5);
    let mut cur = spec.active_station.min(count - 1);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_subway_map(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, rect, .. } => {
                let u = ((x - rect.width * 0.10) / (rect.width * 0.78).max(1.0)).clamp(0.0, 1.0);
                cur = (u * (count - 1) as f32).round() as usize;
                on_station(cur);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                cur = if dy < 0.0 { (cur + 1).min(count - 1) } else { cur.saturating_sub(1) };
                on_station(cur);
            }
            _ => {}
        },
    )
}

/// Seat availability status for [`SeatMapSpec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatState {
    Available,
    Selected,
    Vip,
    Occupied,
}

/// Visual configuration for a cinema / flight seat-map selector.
#[derive(Debug, Clone)]
pub struct SeatMapSpec {
    pub rows: usize,
    pub cols: usize,
    pub seats: Vec<SeatState>,
}

impl Default for SeatMapSpec {
    fn default() -> Self {
        let rows = 5;
        let cols = 8;
        let mut seats = vec![SeatState::Available; rows * cols];
        for s in seats.iter_mut().take(cols) {
            *s = SeatState::Vip;
        }
        for &occ in &[10, 11, 19, 20, 27, 28, 35] {
            if occ < seats.len() {
                seats[occ] = SeatState::Occupied;
            }
        }
        seats[18] = SeatState::Selected;
        seats[21] = SeatState::Selected;
        Self { rows, cols, seats }
    }
}

/// Paints a curved screen/stage arc with tiered selectable seat icons and a status legend.
pub fn paint_seat_map(ctx: &mut DrawCtx<'_>, spec: &SeatMapSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 10.0);

    // Curved cinema screen arc across the top.
    let mut arc = Vec::with_capacity(21);
    for i in 0..=20 {
        let u = i as f32 / 20.0;
        let x = 28.0 + u * (rect.width - 56.0);
        let y = 24.0 - ((u * std::f32::consts::PI).sin()) * 10.0;
        arc.push((x, y));
    }
    ctx.polyline(&arc, 3.0, Color::rgba(0.45, 0.78, 1.0, 0.85));
    ctx.text_center(0.0, 24.0, rect.width, 12.0, "SCREEN", 8.5, Color::rgba(0.68, 0.78, 0.90, 0.88));

    let rows = spec.rows.max(1);
    let cols = spec.cols.max(1);
    let pad_x = 24.0;
    let top_y = 44.0;
    let grid_w = (rect.width - pad_x * 2.0).max(60.0);
    let grid_h = (rect.height - top_y - 24.0).max(60.0);
    let cell_w = grid_w / cols as f32;
    let cell_h = grid_h / rows as f32;
    let sw = (cell_w * 0.72).clamp(12.0, 28.0);
    let sh = (cell_h * 0.68).clamp(10.0, 22.0);

    for r in 0..rows {
        for c in 0..cols {
            let state = spec.seats.get(r * cols + c).copied().unwrap_or(SeatState::Available);
            let cx = pad_x + (c as f32 + 0.5) * cell_w;
            let cy = top_y + (r as f32 + 0.5) * cell_h;
            let col = match state {
                SeatState::Available => Color::rgba(0.24, 0.28, 0.34, 1.0),
                SeatState::Selected => Color::rgba(0.22, 0.86, 0.54, 1.0),
                SeatState::Vip => Color::rgba(0.92, 0.68, 0.20, 1.0),
                SeatState::Occupied => Color::rgba(0.48, 0.18, 0.20, 0.75),
            };
            ctx.rounded_rect(cx - sw * 0.5, cy - sh * 0.5, sw, sh, 4.0, col);
        }
    }

    let sel_cnt = spec.seats.iter().filter(|&&s| s == SeatState::Selected).count();
    ctx.text_center(0.0, rect.height - 17.0, rect.width, 13.0, format!("SELECTED: {sel_cnt}  (CLICK SEAT)"), 9.0, Color::rgba(0.84, 0.88, 0.94, 0.92));
}

/// Interactive seat-map selector: click any available or VIP seat to toggle selection.
pub fn seat_map_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: SeatMapSpec,
    mut on_toggle: impl FnMut(usize) + 'static,
) -> impl View {
    let rows = spec.rows.max(1);
    let cols = spec.cols.max(1);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_seat_map(&mut ctx, &paint_spec);
        },
        move |ev| {
            if let CanvasPointerEvent::Down { x, y, rect, .. } = ev {
                let pad_x = 24.0;
                let top_y = 44.0;
                let gw = (rect.width - pad_x * 2.0).max(1.0);
                let gh = (rect.height - top_y - 24.0).max(1.0);
                if y >= top_y && y <= top_y + gh && x >= pad_x && x <= pad_x + gw {
                    let c = (((x - pad_x) / gw) * cols as f32).floor().clamp(0.0, (cols - 1) as f32) as usize;
                    let r = (((y - top_y) / gh) * rows as f32).floor().clamp(0.0, (rows - 1) as f32) as usize;
                    on_toggle(r * cols + c);
                }
            }
        },
    )
}
