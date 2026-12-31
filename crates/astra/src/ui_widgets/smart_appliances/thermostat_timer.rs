//! Nest-style smart thermostat dial and Braun / Time-Timer receding red-wedge countdown dial.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Visual configuration for a Nest-style smart thermostat dial.
#[derive(Debug, Clone)]
pub struct ThermostatSpec {
    pub target_c: f32,
    pub ambient_c: f32,
    pub min_c: f32,
    pub max_c: f32,
    pub eco: bool,
}

impl Default for ThermostatSpec {
    fn default() -> Self {
        Self {
            target_c: 23.0,
            ambient_c: 20.5,
            min_c: 15.0,
            max_c: 30.0,
            eco: true,
        }
    }
}

/// Paints a brushed-metal smart thermostat with heating/cooling arc, ambient tick, and eco badge.
pub fn paint_thermostat_dial(ctx: &mut DrawCtx<'_>, spec: &ThermostatSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 12.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.52;
    let r = (rect.width.min(rect.height) * 0.40).max(40.0);
    let span = (spec.max_c - spec.min_c).max(1.0);
    let t_norm = ((spec.target_c - spec.min_c) / span).clamp(0.0, 1.0);
    let a_norm = ((spec.ambient_c - spec.min_c) / span).clamp(0.0, 1.0);

    let heating = spec.target_c > spec.ambient_c + 0.2;
    let cooling = spec.target_c < spec.ambient_c - 0.2;
    let (accent, mode_lbl) = if heating {
        (Color::rgba(0.96, 0.44, 0.16, 1.0), "HEATING")
    } else if cooling {
        (Color::rgba(0.22, 0.66, 0.98, 1.0), "COOLING")
    } else {
        (Color::rgba(0.28, 0.86, 0.56, 1.0), "AT TARGET")
    };

    // Brushed outer steel ring + tinted inner display glass.
    ctx.circle(cx, cy, r + 6.0, Color::rgba(0.32, 0.35, 0.40, 1.0));
    ctx.circle(cx, cy, r, Color::rgba(0.08 + accent.r * 0.18, 0.09 + accent.g * 0.12, 0.11 + accent.b * 0.14, 1.0));

    // Radial tick ring (-210 deg to +30 deg).
    let start_ang = -PI * 1.166_67;
    let sweep = PI * 1.333_33;
    let ticks = 36usize;
    let lo = t_norm.min(a_norm);
    let hi = t_norm.max(a_norm);
    for i in 0..=ticks {
        let u = i as f32 / ticks as f32;
        let ang = start_ang + u * sweep;
        let in_band = u >= lo && u <= hi;
        let col = if in_band { Color::rgba(1.0, 1.0, 1.0, 0.95) } else { Color::rgba(1.0, 1.0, 1.0, 0.20) };
        ctx.line(
            cx + ang.cos() * (r - 14.0),
            cy + ang.sin() * (r - 14.0),
            cx + ang.cos() * (r - 4.0),
            cy + ang.sin() * (r - 4.0),
            if in_band { 2.2 } else { 1.2 },
            col,
        );
    }

    ctx.text_center(cx - r * 0.7, cy - 34.0, r * 1.4, 14.0, mode_lbl, 9.0, accent);
    ctx.text_center(cx - r * 0.7, cy - 16.0, r * 1.4, 34.0, format!("{:.1}°", spec.target_c), 26.0, Color::rgba(0.98, 0.98, 1.0, 1.0));
    ctx.text_center(cx - r * 0.7, cy + 20.0, r * 1.4, 14.0, format!("AMBIENT {:.1}°C", spec.ambient_c), 8.5, Color::rgba(0.80, 0.84, 0.90, 0.90));
    if spec.eco {
        ctx.text_center(cx - 24.0, cy + 36.0, 48.0, 13.0, "ECO", 8.5, Color::rgba(0.28, 0.92, 0.56, 1.0));
    }
}

/// Interactive Nest-style thermostat: drag horizontally or scroll to adjust target temperature.
pub fn thermostat_dial_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: ThermostatSpec,
    mut on_target: impl FnMut(f32) + 'static,
) -> impl View {
    let mut cur = spec.target_c.clamp(spec.min_c, spec.max_c);
    let min_c = spec.min_c;
    let max_c = spec.max_c;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_thermostat_dial(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, rect, .. }
            | CanvasPointerEvent::Drag { x, rect, .. } => {
                let u = (x / rect.width.max(1.0)).clamp(0.0, 1.0);
                cur = ((min_c + u * (max_c - min_c)) * 2.0).round() * 0.5;
                on_target(cur);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                cur = (cur - dy.signum() * 0.5).clamp(min_c, max_c);
                on_target(cur);
            }
            _ => {}
        },
    )
}

/// Visual configuration for a Braun / Time-Timer 60-minute visual countdown dial.
#[derive(Debug, Clone)]
pub struct TimeTimerSpec {
    /// Remaining minutes `0.0..=60.0`.
    pub minutes: f32,
    pub label: String,
    pub wedge_color: Color,
}

impl Default for TimeTimerSpec {
    fn default() -> Self {
        Self {
            minutes: 25.0,
            label: "FOCUS TIMER".into(),
            wedge_color: Color::rgba(0.90, 0.20, 0.20, 1.0),
        }
    }
}

/// Paints a classic Braun / Time-Timer 60-minute countdown dial with a receding crimson pie wedge.
pub fn paint_time_timer(ctx: &mut DrawCtx<'_>, spec: &TimeTimerSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.09, 0.11, 1.0), 12.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.52;
    let r = (rect.width.min(rect.height) * 0.38).max(36.0);
    let mins = spec.minutes.clamp(0.0, 60.0);

    // Classic matte white dial face inside dark frame.
    ctx.circle(cx, cy, r + 4.0, Color::rgba(0.20, 0.22, 0.26, 1.0));
    ctx.circle(cx, cy, r, Color::rgba(0.95, 0.94, 0.91, 1.0));

    // Receding crimson pie wedge from 12 o'clock counter-clockwise/clockwise proportional to minutes.
    let wedge_steps = (mins * 1.5).ceil().max(0.0) as usize;
    let wedge_r = r * 0.78;
    for i in 0..wedge_steps {
        let frac = (i as f32 + 0.5) / 90.0;
        if frac * 60.0 > mins {
            break;
        }
        let ang = -PI * 0.5 + frac * PI * 2.0;
        ctx.line(cx, cy, cx + ang.cos() * wedge_r, cy + ang.sin() * wedge_r, 4.2, spec.wedge_color);
    }

    // 12 major 5-minute ticks + cardinal numbers (0, 15, 30, 45).
    let ink = Color::rgba(0.12, 0.13, 0.16, 1.0);
    for i in 0..12 {
        let ang = -PI * 0.5 + (i as f32 / 12.0) * PI * 2.0;
        ctx.line(
            cx + ang.cos() * (r - 9.0),
            cy + ang.sin() * (r - 9.0),
            cx + ang.cos() * (r - 2.0),
            cy + ang.sin() * (r - 2.0),
            if i % 3 == 0 { 2.4 } else { 1.2 },
            ink,
        );
    }
    ctx.circle(cx, cy, 8.0, Color::rgba(0.18, 0.20, 0.24, 1.0));

    ctx.text_center(0.0, 4.0, rect.width, 13.0, &spec.label, 9.5, Color::rgba(0.88, 0.91, 0.96, 0.95));
    ctx.text_center(0.0, rect.height - 16.0, rect.width, 14.0, format!("{:.0} MIN LEFT", mins), 9.5, Color::rgba(0.96, 0.52, 0.48, 1.0));
}

/// Interactive Time-Timer: click/drag radially or scroll to set remaining focus minutes (`0..=60`).
pub fn time_timer_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: TimeTimerSpec,
    mut on_minutes: impl FnMut(f32) + 'static,
) -> impl View {
    let mut mins = spec.minutes.clamp(0.0, 60.0);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_time_timer(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, y, rect, .. }
            | CanvasPointerEvent::Drag { x, y, rect, .. } => {
                let ang = (y - rect.height * 0.52).atan2(x - rect.width * 0.5) + PI * 0.5;
                mins = ((ang.rem_euclid(PI * 2.0) / (PI * 2.0)) * 60.0).round().clamp(0.0, 60.0);
                on_minutes(mins);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                mins = (mins - dy.signum() * 5.0).clamp(0.0, 60.0);
                on_minutes(mins);
            }
            _ => {}
        },
    )
}
