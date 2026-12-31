//! Analog chronograph watch face and 24-hour radial sleep / time-range ring.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Visual configuration for an analog chronograph watch face.
#[derive(Debug, Clone)]
pub struct ChronographSpec {
    pub hours: f32,
    pub minutes: f32,
    pub seconds: f32,
    /// Chronograph elapsed minutes (`0.0..30.0`) shown in the left subdial.
    pub chrono_mins: f32,
    pub label: String,
    pub lume_accent: Color,
}

impl Default for ChronographSpec {
    fn default() -> Self {
        Self {
            hours: 10.0,
            minutes: 10.0,
            seconds: 32.0,
            chrono_mins: 12.0,
            label: "ASTRA CHRONO".into(),
            lume_accent: Color::rgba(0.32, 0.94, 0.68, 1.0),
        }
    }
}

fn paint_subdial(ctx: &mut DrawCtx<'_>, center: (f32, f32), r: f32, frac: f32, caption: &str) {
    let (cx, cy) = center;
    ctx.circle(cx, cy, r, Color::rgba(0.06, 0.07, 0.09, 1.0));
    for i in 0..12 {
        let ang = -PI * 0.5 + (i as f32 / 12.0) * PI * 2.0;
        let len = if i % 3 == 0 { 4.0 } else { 2.0 };
        ctx.hairline(
            cx + ang.cos() * (r - len),
            cy + ang.sin() * (r - len),
            cx + ang.cos() * (r - 1.0),
            cy + ang.sin() * (r - 1.0),
            Color::rgba(0.75, 0.78, 0.84, 0.65),
        );
    }
    let ang = -PI * 0.5 + frac.rem_euclid(1.0) * PI * 2.0;
    ctx.line(
        cx,
        cy,
        cx + ang.cos() * (r * 0.72),
        cy + ang.sin() * (r * 0.72),
        1.6,
        Color::rgba(0.95, 0.36, 0.28, 1.0),
    );
    ctx.circle(cx, cy, 2.0, Color::rgba(0.88, 0.90, 0.94, 1.0));
    ctx.text_center(cx - r, cy + r * 0.25, r * 2.0, 10.0, caption, 7.5, Color::rgba(0.76, 0.80, 0.86, 0.92));
}

/// Paints a dark-bezel analog chronograph watch face with lume indices, two subdials, and hands.
pub fn paint_chronograph(ctx: &mut DrawCtx<'_>, spec: &ChronographSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 12.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.5;
    let r = (rect.width.min(rect.height) * 0.44).max(36.0);

    // Metallic bezel & matte dial face.
    ctx.circle(cx, cy, r + 4.0, Color::rgba(0.24, 0.26, 0.30, 1.0));
    ctx.circle(cx, cy, r, Color::rgba(0.09, 0.10, 0.13, 1.0));

    // 60 minute ticks + 12 luminous baton hour indices.
    for i in 0..60 {
        let ang = -PI * 0.5 + (i as f32 / 60.0) * PI * 2.0;
        let major = i % 5 == 0;
        let inner = if major { r - 11.0 } else { r - 5.0 };
        let outer = r - 2.0;
        let col = if major { spec.lume_accent } else { Color::rgba(0.62, 0.66, 0.72, 0.55) };
        ctx.line(
            cx + ang.cos() * inner,
            cy + ang.sin() * inner,
            cx + ang.cos() * outer,
            cy + ang.sin() * outer,
            if major { 2.4 } else { 1.0 },
            col,
        );
    }

    ctx.text_center(cx - r * 0.6, cy - r * 0.46, r * 1.2, 12.0, &spec.label, 8.5, Color::rgba(0.88, 0.91, 0.95, 0.95));

    // Left (30m chrono) and right (running seconds) subdials.
    let sub_r = (r * 0.23).max(12.0);
    paint_subdial(ctx, (cx - r * 0.38, cy + r * 0.04), sub_r, spec.chrono_mins / 30.0, "30M");
    paint_subdial(ctx, (cx + r * 0.38, cy + r * 0.04), sub_r, spec.seconds / 60.0, "SEC");

    // Hour, minute, and crimson chronograph second hands.
    let hr_ang = -PI * 0.5 + (((spec.hours % 12.0) + spec.minutes / 60.0) / 12.0) * PI * 2.0;
    let min_ang = -PI * 0.5 + ((spec.minutes + spec.seconds / 60.0) / 60.0) * PI * 2.0;
    let sec_ang = -PI * 0.5 + (spec.seconds / 60.0) * PI * 2.0;

    ctx.line(cx, cy, cx + hr_ang.cos() * (r * 0.50), cy + hr_ang.sin() * (r * 0.50), 4.2, Color::rgba(0.92, 0.94, 0.97, 1.0));
    ctx.line(cx, cy, cx + min_ang.cos() * (r * 0.72), cy + min_ang.sin() * (r * 0.72), 3.0, Color::rgba(0.95, 0.96, 0.98, 1.0));
    ctx.line(
        cx - sec_ang.cos() * (r * 0.18),
        cy - sec_ang.sin() * (r * 0.18),
        cx + sec_ang.cos() * (r * 0.82),
        cy + sec_ang.sin() * (r * 0.82),
        1.5,
        Color::rgba(0.96, 0.28, 0.24, 1.0),
    );
    ctx.circle(cx, cy, 4.0, Color::rgba(0.92, 0.94, 0.98, 1.0));
}

/// Interactive chronograph watch face: click to advance +5 seconds, scroll to scrub minutes.
pub fn chronograph_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: ChronographSpec,
    mut on_step_secs: impl FnMut(f32) + 'static,
) -> impl View {
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_chronograph(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { .. } => on_step_secs(5.0),
            CanvasPointerEvent::Wheel { dy, .. } => on_step_secs(if dy < 0.0 { 60.0 } else { -60.0 }),
            _ => {}
        },
    )
}

/// Visual configuration for a 24-hour radial sleep / schedule range picker.
#[derive(Debug, Clone)]
pub struct RadialTimeRangeSpec {
    pub label: String,
    /// Start hour in `0.0..24.0` (e.g. `23.0` = 23:00).
    pub start_hour: f32,
    /// End hour in `0.0..24.0` (e.g. `7.0` = 07:00).
    pub end_hour: f32,
    pub accent: Color,
}

impl Default for RadialTimeRangeSpec {
    fn default() -> Self {
        Self {
            label: "SLEEP WINDOW".into(),
            start_hour: 23.0,
            end_hour: 7.0,
            accent: Color::rgba(0.42, 0.64, 0.98, 1.0),
        }
    }
}

fn hour_to_angle(hour: f32) -> f32 {
    -PI * 0.5 + (hour.rem_euclid(24.0) / 24.0) * PI * 2.0
}

fn angle_to_hour(dx: f32, dy: f32) -> f32 {
    let raw = dy.atan2(dx) + PI * 0.5;
    ((raw.rem_euclid(PI * 2.0) / (PI * 2.0)) * 24.0 * 4.0).round() / 4.0
}

fn format_hhmm(hour: f32) -> String {
    let total_mins = (hour.rem_euclid(24.0) * 60.0).round() as u32 % 1440;
    format!("{:02}:{:02}", total_mins / 60, total_mins % 60)
}

/// Paints a 24-hour radial sleep/schedule ring with midnight-wrapping arc and dual start/end handles.
pub fn paint_radial_time_range(ctx: &mut DrawCtx<'_>, spec: &RadialTimeRangeSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.07, 0.08, 0.11, 1.0), 12.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.52;
    let r = (rect.width.min(rect.height) * 0.36).max(32.0);

    ctx.text_center(0.0, 4.0, rect.width, 14.0, &spec.label, 9.5, Color::rgba(0.88, 0.91, 0.96, 0.95));

    // Background 24h track + hour tick marks.
    let steps = 72;
    let mut ring_pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let ang = -PI * 0.5 + (i as f32 / steps as f32) * PI * 2.0;
        ring_pts.push((cx + ang.cos() * r, cy + ang.sin() * r));
    }
    ctx.polyline(&ring_pts, 10.0, Color::rgba(0.16, 0.18, 0.23, 1.0));

    for h in 0..24 {
        let ang = hour_to_angle(h as f32);
        let major = h % 6 == 0;
        let inner = r - if major { 14.0 } else { 10.0 };
        let outer = r - 7.0;
        ctx.hairline(
            cx + ang.cos() * inner,
            cy + ang.sin() * inner,
            cx + ang.cos() * outer,
            cy + ang.sin() * outer,
            Color::rgba(0.68, 0.72, 0.78, if major { 0.85 } else { 0.40 }),
        );
    }

    // Active range arc (handles midnight wrap cleanly).
    let span = (spec.end_hour - spec.start_hour).rem_euclid(24.0);
    let span = if span < 0.25 { 24.0 } else { span };
    let arc_steps = ((span / 24.0) * 64.0).ceil().max(4.0) as usize;
    let mut arc_pts = Vec::with_capacity(arc_steps + 1);
    for i in 0..=arc_steps {
        let h = spec.start_hour + span * (i as f32 / arc_steps as f32);
        let ang = hour_to_angle(h);
        arc_pts.push((cx + ang.cos() * r, cy + ang.sin() * r));
    }
    ctx.polyline(&arc_pts, 10.0, spec.accent);

    // Start (amber) & end (cyan) draggable handles.
    let s_ang = hour_to_angle(spec.start_hour);
    let e_ang = hour_to_angle(spec.end_hour);
    ctx.circle(cx + s_ang.cos() * r, cy + s_ang.sin() * r, 7.0, Color::rgba(0.98, 0.74, 0.28, 1.0));
    ctx.circle(cx + e_ang.cos() * r, cy + e_ang.sin() * r, 7.0, Color::rgba(0.32, 0.90, 0.96, 1.0));

    // Center duration + range readout.
    let hrs = span.floor() as u32;
    let mins = ((span - span.floor()) * 60.0).round() as u32;
    let dur_txt = format!("{hrs}h {mins:02}m");
    let win_txt = format!("{} - {}", format_hhmm(spec.start_hour), format_hhmm(spec.end_hour));
    ctx.text_center(cx - r * 0.7, cy - 13.0, r * 1.4, 18.0, dur_txt, 14.5, Color::rgba(0.97, 0.98, 1.0, 1.0));
    ctx.text_center(cx - r * 0.7, cy + 5.0, r * 1.4, 14.0, win_txt, 9.5, Color::rgba(0.66, 0.82, 1.0, 1.0));
}

/// Interactive 24-hour radial time-range ring: click/drag near either handle to adjust start or end hour.
pub fn radial_time_range_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: RadialTimeRangeSpec,
    mut on_change: impl FnMut(f32, f32) + 'static,
) -> impl View {
    let mut start_h = spec.start_hour;
    let mut end_h = spec.end_hour;
    let mut dragging_start: Option<bool> = None;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_radial_time_range(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, y, rect, .. } => {
                let cx = rect.width * 0.5;
                let cy = rect.height * 0.52;
                let r = (rect.width.min(rect.height) * 0.36).max(32.0);
                let s_ang = hour_to_angle(start_h);
                let e_ang = hour_to_angle(end_h);
                let ds = (x - (cx + s_ang.cos() * r)).hypot(y - (cy + s_ang.sin() * r));
                let de = (x - (cx + e_ang.cos() * r)).hypot(y - (cy + e_ang.sin() * r));
                let pick_start = ds <= de;
                dragging_start = Some(pick_start);
                let h = angle_to_hour(x - cx, y - cy);
                if pick_start {
                    start_h = h;
                } else {
                    end_h = h;
                }
                on_change(start_h, end_h);
            }
            CanvasPointerEvent::Drag { x, y, rect, .. } => {
                if let Some(pick_start) = dragging_start {
                    let h = angle_to_hour(x - rect.width * 0.5, y - rect.height * 0.52);
                    if pick_start {
                        start_h = h;
                    } else {
                        end_h = h;
                    }
                    on_change(start_h, end_h);
                }
            }
            CanvasPointerEvent::Up { .. } => dragging_start = None,
            _ => {}
        },
    )
}
