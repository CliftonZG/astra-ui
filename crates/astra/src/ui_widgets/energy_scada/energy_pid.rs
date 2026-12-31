//! Smart energy / solar power-flow diagram and P&ID industrial pipe, valve & tank mimic.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;

/// Visual configuration for a 4-node Home Energy / Solar Power-Flow diagram.
#[derive(Debug, Clone)]
pub struct EnergyFlowSpec {
    pub solar_kw: f32,
    pub home_kw: f32,
    /// Positive = charging, negative = discharging.
    pub battery_kw: f32,
    pub battery_soc: f32,
    /// Positive = exporting to grid, negative = importing.
    pub grid_kw: f32,
    /// Animation phase `0.0..1.0` for moving power dots along flow lines.
    pub flow_phase: f32,
}

impl Default for EnergyFlowSpec {
    fn default() -> Self {
        Self {
            solar_kw: 4.8,
            home_kw: 2.3,
            battery_kw: 1.6,
            battery_soc: 0.82,
            grid_kw: 0.9,
            flow_phase: 0.35,
        }
    }
}

fn paint_energy_node(
    ctx: &mut DrawCtx<'_>,
    center: (f32, f32),
    r: f32,
    title: &str,
    reading: &str,
    accent: Color,
) {
    let (cx, cy) = center;
    ctx.circle(cx, cy, r + 2.5, accent);
    ctx.circle(cx, cy, r, Color::rgba(0.09, 0.11, 0.14, 1.0));
    ctx.text_center(cx - r, cy - 12.0, r * 2.0, 12.0, title, 8.5, Color::rgba(0.84, 0.88, 0.94, 0.92));
    ctx.text_center(cx - r, cy + 1.0, r * 2.0, 14.0, reading, 10.0, accent);
}

fn paint_flow_line(ctx: &mut DrawCtx<'_>, a: (f32, f32), b: (f32, f32), phase: f32, color: Color) {
    ctx.line(a.0, a.1, b.0, b.1, 2.4, Color::rgba(color.r, color.g, color.b, 0.38));
    for i in 0..3 {
        let t = (phase + i as f32 / 3.0).rem_euclid(1.0);
        let px = a.0 + (b.0 - a.0) * t;
        let py = a.1 + (b.1 - a.1) * t;
        ctx.circle(px, py, 3.2, color);
    }
}

/// Paints a 4-node solar/battery/home/grid power-flow diagram with animated flow pulses.
pub fn paint_energy_flow(ctx: &mut DrawCtx<'_>, spec: &EnergyFlowSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 10.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.52;
    let dx = (rect.width * 0.31).min(110.0);
    let dy = (rect.height * 0.30).min(64.0);
    let nr = 30.0;

    let solar = (cx, cy - dy);
    let home = (cx, cy + dy);
    let batt = (cx - dx, cy);
    let grid = (cx + dx, cy);

    let solar_col = Color::rgba(0.98, 0.78, 0.20, 1.0);
    let home_col = Color::rgba(0.32, 0.80, 0.98, 1.0);
    let batt_col = Color::rgba(0.24, 0.90, 0.54, 1.0);
    let grid_col = Color::rgba(0.76, 0.54, 0.98, 1.0);

    // Animated directional power flow lines.
    paint_flow_line(ctx, solar, home, spec.flow_phase, solar_col);
    paint_flow_line(ctx, solar, batt, spec.flow_phase, batt_col);
    paint_flow_line(ctx, solar, grid, spec.flow_phase, grid_col);
    paint_flow_line(ctx, batt, home, spec.flow_phase, home_col);

    paint_energy_node(ctx, solar, nr, "SOLAR", &format!("{:.1} kW", spec.solar_kw), solar_col);
    paint_energy_node(ctx, home, nr, "HOME", &format!("{:.1} kW", spec.home_kw), home_col);
    paint_energy_node(ctx, batt, nr, "BATT", &format!("{:.0}%", spec.battery_soc * 100.0), batt_col);
    paint_energy_node(ctx, grid, nr, "GRID", &format!("{:+.1} kW", spec.grid_kw), grid_col);
}

/// Interactive energy flow diagram: click to advance flow pulse phase.
pub fn energy_flow_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: EnergyFlowSpec,
    mut on_pulse: impl FnMut() + 'static,
) -> impl View {
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_energy_flow(&mut ctx, &paint_spec);
        },
        move |ev| {
            if matches!(ev, CanvasPointerEvent::Down { .. }) {
                on_pulse();
            }
        },
    )
}

/// Visual configuration for a P&ID industrial pipe, valve & pressurized tank mimic.
#[derive(Debug, Clone)]
pub struct PidMimicSpec {
    pub valve_open: bool,
    /// Tank fill level `0.0..=1.0`.
    pub tank_level: f32,
    pub pressure_bar: f32,
}

impl Default for PidMimicSpec {
    fn default() -> Self {
        Self {
            valve_open: true,
            tank_level: 0.68,
            pressure_bar: 4.2,
        }
    }
}

/// Paints a P&ID mimic with inflow pipe, rotating ball valve handle, and pressurized fluid tank.
pub fn paint_pid_mimic(ctx: &mut DrawCtx<'_>, spec: &PidMimicSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 10.0);

    let pipe_y = rect.height * 0.52;
    let valve_x = rect.width * 0.34;
    let tank_x = rect.width * 0.62;
    let tank_w = (rect.width * 0.28).clamp(58.0, 96.0);
    let tank_h = (rect.height - 52.0).max(70.0);
    let tank_y = 26.0;

    let fluid = Color::rgba(0.20, 0.74, 0.96, 1.0);
    let active_pipe = if spec.valve_open { fluid } else { Color::rgba(0.28, 0.32, 0.38, 1.0) };

    // Left inlet pipe + right feed pipe to tank.
    ctx.line(18.0, pipe_y, valve_x - 16.0, pipe_y, 10.0, fluid);
    ctx.line(valve_x + 16.0, pipe_y, tank_x, pipe_y, 10.0, active_pipe);

    // Valve body + rotating T-handle (horizontal = OPEN, vertical = CLOSED).
    ctx.circle(valve_x, pipe_y, 16.0, Color::rgba(0.24, 0.27, 0.32, 1.0));
    let v_col = if spec.valve_open { Color::rgba(0.24, 0.92, 0.52, 1.0) } else { Color::rgba(0.96, 0.30, 0.28, 1.0) };
    if spec.valve_open {
        ctx.line(valve_x - 18.0, pipe_y, valve_x + 18.0, pipe_y, 5.0, v_col);
    } else {
        ctx.line(valve_x, pipe_y - 18.0, valve_x, pipe_y + 18.0, 5.0, v_col);
    }
    ctx.text_center(valve_x - 36.0, pipe_y + 22.0, 72.0, 14.0, if spec.valve_open { "V1 OPEN" } else { "V1 SHUT" }, 9.0, v_col);

    // Pressurized tank vessel + fluid fill + pressure readout.
    ctx.rounded_rect(tank_x, tank_y, tank_w, tank_h, 14.0, Color::rgba(0.18, 0.20, 0.24, 1.0));
    let lvl = spec.tank_level.clamp(0.0, 1.0);
    let fh = (tank_h - 8.0) * lvl;
    ctx.rounded_rect(tank_x + 4.0, tank_y + tank_h - 4.0 - fh, tank_w - 8.0, fh.max(4.0), 8.0, Color::rgba(0.18, 0.68, 0.92, 0.85));
    ctx.text_center(tank_x, tank_y + tank_h * 0.36, tank_w, 16.0, format!("{:.0}%", lvl * 100.0), 12.0, Color::rgba(0.98, 0.98, 1.0, 1.0));
    ctx.text_center(tank_x, tank_y + tank_h + 4.0, tank_w, 14.0, format!("{:.1} BAR", spec.pressure_bar), 9.0, Color::rgba(0.84, 0.88, 0.94, 0.92));
    ctx.text(10.0, 6.0, rect.width - 20.0, 13.0, "P&ID VALVE & TANK  (CLICK VALVE)", 9.0, Color::rgba(0.76, 0.80, 0.86, 0.9));
}

/// Interactive P&ID mimic: click to toggle valve open/shut, scroll to adjust tank level.
pub fn pid_mimic_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: PidMimicSpec,
    mut on_change: impl FnMut(bool, f32) + 'static,
) -> impl View {
    let mut open = spec.valve_open;
    let mut lvl = spec.tank_level.clamp(0.0, 1.0);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_pid_mimic(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { .. } => {
                open = !open;
                on_change(open, lvl);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                lvl = (lvl - dy.signum() * 0.05).clamp(0.0, 1.0);
                on_change(open, lvl);
            }
            _ => {}
        },
    )
}
