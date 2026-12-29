//! Multi-column Week Time-Grid Calendar (Apple Calendar / Cron / Google Calendar)
//! with overlap lane layout, 15-minute snap drag/resize, and GPU canvas rendering.

use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};
use std::collections::BTreeMap;

/// Left hour-label gutter width in pixels.
pub const CAL_TIME_GUTTER_W: f32 = 54.0;
/// Top day-of-week header height in pixels.
pub const CAL_HEADER_H: f32 = 28.0;

/// One scheduled event block on a week calendar.
#[derive(Debug, Clone, PartialEq)]
pub struct CalendarEvent {
    pub id: u64,
    pub title: String,
    pub day_index: usize,
    /// Minutes since midnight (e.g., `9 * 60 + 30` = `09:30`).
    pub start_minute: u16,
    pub end_minute: u16,
    pub color: Color,
    pub location: String,
}

impl CalendarEvent {
    #[must_use]
    pub fn new(
        id: u64,
        title: impl Into<String>,
        day_index: usize,
        start_minute: u16,
        end_minute: u16,
        color: impl Into<Color>,
    ) -> Self {
        Self {
            id,
            title: title.into(),
            day_index: day_index.min(6),
            start_minute,
            end_minute: end_minute.max(start_minute + 15),
            color: color.into(),
            location: String::new(),
        }
    }
}

/// Week calendar grid state.
#[derive(Debug, Clone)]
pub struct CalendarWeekState {
    pub week_label: String,
    pub day_labels: [String; 7],
    pub start_hour: u8,
    pub end_hour: u8,
    pub current_day: usize,
    pub current_minute: u16,
    pub selected_event: Option<u64>,
    pub events: Vec<CalendarEvent>,
}

impl CalendarWeekState {
    #[must_use]
    pub fn new(week_label: impl Into<String>) -> Self {
        Self {
            week_label: week_label.into(),
            day_labels: [
                "Mon".into(),
                "Tue".into(),
                "Wed".into(),
                "Thu".into(),
                "Fri".into(),
                "Sat".into(),
                "Sun".into(),
            ],
            start_hour: 8,
            end_hour: 18,
            current_day: 1,
            current_minute: 13 * 60 + 30,
            selected_event: None,
            events: Vec::new(),
        }
    }

    /// Moves `event_id` to `new_day` and `new_start_minute` (snapped to 15-min increments).
    pub fn move_event(&mut self, event_id: u64, new_day: usize, new_start_minute: u16) -> bool {
        let Some(ev) = self.events.iter_mut().find(|e| e.id == event_id) else {
            return false;
        };
        let dur = ev.end_minute.saturating_sub(ev.start_minute).max(15);
        let snapped = ((new_start_minute + 7) / 15) * 15;
        let max_start = (24 * 60_u16).saturating_sub(dur);
        ev.day_index = new_day.min(6);
        ev.start_minute = snapped.min(max_start);
        ev.end_minute = ev.start_minute + dur;
        true
    }

    /// Adjusts `event_id`'s duration by `delta_minutes` (minimum 15 minutes).
    pub fn resize_event(&mut self, event_id: u64, delta_minutes: i16) -> bool {
        let Some(ev) = self.events.iter_mut().find(|e| e.id == event_id) else {
            return false;
        };
        let next_end = (ev.end_minute as i32 + delta_minutes as i32)
            .clamp(ev.start_minute as i32 + 15, 24 * 60) as u16;
        ev.end_minute = next_end;
        true
    }

    /// Computes `(lane_index, total_lanes)` for every event on `day_index` so overlapping
    /// meetings render cleanly side-by-side without occluding each other.
    #[must_use]
    pub fn overlap_lanes(&self, day_index: usize) -> BTreeMap<u64, (usize, usize)> {
        let mut day_events: Vec<&CalendarEvent> = self
            .events
            .iter()
            .filter(|e| e.day_index == day_index)
            .collect();
        day_events.sort_by_key(|e| (e.start_minute, e.end_minute));

        let mut lane_ends: Vec<u16> = Vec::new();
        let mut assigned: Vec<(u64, usize)> = Vec::new();
        for ev in &day_events {
            let mut placed = None;
            for (li, end_m) in lane_ends.iter_mut().enumerate() {
                if *end_m <= ev.start_minute {
                    *end_m = ev.end_minute;
                    placed = Some(li);
                    break;
                }
            }
            let lane = match placed {
                Some(l) => l,
                None => {
                    lane_ends.push(ev.end_minute);
                    lane_ends.len() - 1
                }
            };
            assigned.push((ev.id, lane));
        }

        let total = lane_ends.len().max(1);
        assigned.into_iter().map(|(id, l)| (id, (l, total))).collect()
    }
}

/// Result of clicking on the calendar week grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarHit {
    pub day_index: usize,
    pub minute: u16,
    pub event_id: Option<u64>,
}

/// Paints the 7-day time-grid calendar onto `ctx`.
pub fn paint_calendar_week_grid(
    ctx: &mut DrawCtx<'_>,
    state: &CalendarWeekState,
    theme: &ThemeTokens,
) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.08, 0.09, 0.12, 1.0), 10.0);

    let grid_w = (w - CAL_TIME_GUTTER_W).max(70.0);
    let col_w = grid_w / 7.0;
    let hours = (state.end_hour.saturating_sub(state.start_hour)).max(1) as f32;
    let grid_h = (h - CAL_HEADER_H).max(60.0);
    let px_per_min = grid_h / (hours * 60.0);
    let line_col = Color::rgba(0.22, 0.24, 0.30, 0.7);

    // Day headers & vertical dividers.
    ctx.rounded_rect(0.0, 0.0, w, CAL_HEADER_H, 0.0, Color::rgba(0.12, 0.13, 0.18, 1.0));
    for d in 0..7 {
        let dx = CAL_TIME_GUTTER_W + d as f32 * col_w;
        let col = if d == state.current_day { theme.accent } else { theme.foreground };
        ctx.text(dx + 8.0, 6.0, col_w - 12.0, 18.0, &state.day_labels[d], 12.0, col);
        ctx.line(dx, 0.0, dx, h, 1.0, line_col);
    }

    // Hour lines & labels.
    for hr in state.start_hour..=state.end_hour {
        let y = CAL_HEADER_H + (hr - state.start_hour) as f32 * 60.0 * px_per_min;
        ctx.line(CAL_TIME_GUTTER_W, y, w, y, 1.0, line_col);
        ctx.text(6.0, y + 2.0, CAL_TIME_GUTTER_W - 10.0, 16.0, format!("{hr:02}:00"), 10.5, Color::rgba(0.62, 0.66, 0.74, 1.0));
    }

    // Paint events with overlap lanes.
    let start_min_base = state.start_hour as u16 * 60;
    for d in 0..7 {
        let lanes = state.overlap_lanes(d);
        let dx = CAL_TIME_GUTTER_W + d as f32 * col_w;
        for ev in state.events.iter().filter(|e| e.day_index == d) {
            let (lane, total) = lanes.get(&ev.id).copied().unwrap_or((0, 1));
            let lw = (col_w - 4.0) / total as f32;
            let ex = dx + 2.0 + lane as f32 * lw;
            let ey = CAL_HEADER_H + (ev.start_minute.saturating_sub(start_min_base)) as f32 * px_per_min;
            let eh = ((ev.end_minute.saturating_sub(ev.start_minute)) as f32 * px_per_min).max(16.0);
            ctx.rounded_rect(ex, ey + 1.0, (lw - 2.0).max(8.0), eh - 2.0, 5.0, ev.color);
            ctx.text(ex + 5.0, ey + 4.0, (lw - 10.0).max(0.0), eh - 6.0, &ev.title, 11.0, Color::WHITE);
            if state.selected_event == Some(ev.id) {
                let hi = Color::rgba(1.0, 0.92, 0.42, 0.95);
                ctx.line(ex, ey + 1.0, ex + lw - 2.0, ey + 1.0, 2.0, hi);
                ctx.line(ex, ey + eh - 1.0, ex + lw - 2.0, ey + eh - 1.0, 2.0, hi);
            }
        }
    }

    // Current-time red indicator line.
    if state.current_minute >= start_min_base {
        let now_y = CAL_HEADER_H + (state.current_minute - start_min_base) as f32 * px_per_min;
        if now_y >= CAL_HEADER_H && now_y <= h {
            let dx = CAL_TIME_GUTTER_W + state.current_day as f32 * col_w;
            let red = Color::rgba(0.96, 0.30, 0.32, 1.0);
            ctx.circle(dx, now_y, 3.5, red);
            ctx.line(dx, now_y, dx + col_w, now_y, 1.5, red);
        }
    }
}

/// Hit-tests a pointer position `(x, y)` inside `rect` on the week calendar canvas.
#[must_use]
pub fn hit_test_calendar_grid(
    state: &CalendarWeekState,
    x: f32,
    y: f32,
    rect: Rect,
) -> Option<CalendarHit> {
    if x < CAL_TIME_GUTTER_W || y < CAL_HEADER_H {
        return None;
    }
    let col_w = (rect.width - CAL_TIME_GUTTER_W).max(70.0) / 7.0;
    let day_index = (((x - CAL_TIME_GUTTER_W) / col_w).floor() as usize).min(6);
    let hours = (state.end_hour.saturating_sub(state.start_hour)).max(1) as f32;
    let px_per_min = (rect.height - CAL_HEADER_H).max(60.0) / (hours * 60.0);
    let raw_min = state.start_hour as u16 * 60 + ((y - CAL_HEADER_H) / px_per_min).round() as u16;
    let snapped = ((raw_min + 7) / 15) * 15;

    let event_id = state
        .events
        .iter()
        .find(|e| e.day_index == day_index && raw_min >= e.start_minute && raw_min <= e.end_minute)
        .map(|e| e.id);

    Some(CalendarHit {
        day_index,
        minute: snapped,
        event_id,
    })
}
