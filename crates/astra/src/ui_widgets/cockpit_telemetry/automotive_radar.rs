//! Automotive arc tachometer with shift-light LEDs and phosphor radar / sonar sweep scope.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Visual configuration for an automotive arc tachometer & shift-light cluster.
#[derive(Debug, Clone)]
pub struct TachometerSpec {
    pub rpm: f32,
    pub max_rpm: f32,
    pub redline_rpm: f32,
    pub gear: String,
    pub speed_kmh: f32,
}

impl Default for TachometerSpec {
    fn default() -> Self {
        Self {
            rpm: 5400.0,
            max_rpm: 8000.0,
            redline_rpm: 6800.0,
            gear: "4".into(),
            speed_kmh: 118.0,
        }
    }
}

/// Paints a curved automotive tachometer with redline zone, shift-light LED bar, gear, and speed.
pub fn paint_tachometer(ctx: &mut DrawCtx<'_>, spec: &TachometerSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 12.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.58;
    let r = (rect.width.min(rect.height) * 0.38).max(36.0);
    let max_rpm = spec.max_rpm.max(1000.0);
    let rpm_norm = (spec.rpm / max_rpm).clamp(0.0, 1.0);
    let red_norm = (spec.redline_rpm / max_rpm).clamp(0.5, 0.98);

    // Top shift-light LED strip (8 LEDs: green -> amber -> red).
    let leds = 8usize;
    let strip_w = r * 1.3;
    let led_gap = strip_w / leds as f32;
    for i in 0..leds {
        let thresh = 0.55 + (i as f32 / leds as f32) * 0.40;
        let on = rpm_norm >= thresh;
        let col = if i < 3 {
            Color::rgba(0.22, 0.92, 0.48, if on { 1.0 } else { 0.14 })
        } else if i < 6 {
            Color::rgba(0.98, 0.72, 0.16, if on { 1.0 } else { 0.14 })
        } else {
            Color::rgba(0.98, 0.24, 0.22, if on { 1.0 } else { 0.14 })
        };
        let lx = cx - strip_w * 0.5 + (i as f32 + 0.5) * led_gap;
        ctx.circle(lx, 12.0, 4.0, col);
    }

    // Sweeping arc track (-210 deg to +30 deg = 240 deg sweep).
    let start_ang = -PI * 1.166_67;
    let sweep = PI * 1.333_33;
    let segs = 32usize;
    for i in 0..segs {
        let t0 = i as f32 / segs as f32;
        let t1 = (i + 1) as f32 / segs as f32;
        let a0 = start_ang + t0 * sweep;
        let a1 = start_ang + t1 * sweep;
        let active = t0 <= rpm_norm;
        let col = if t0 >= red_norm {
            Color::rgba(0.96, 0.24, 0.22, if active { 1.0 } else { 0.24 })
        } else if active {
            Color::rgba(0.24, 0.80, 0.98, 1.0)
        } else {
            Color::rgba(0.20, 0.22, 0.26, 0.85)
        };
        ctx.line(
            cx + a0.cos() * r,
            cy + a0.sin() * r,
            cx + a1.cos() * r,
            cy + a1.sin() * r,
            8.0,
            col,
        );
    }

    // Needle + center digital gear and speed readout.
    let needle_ang = start_ang + rpm_norm * sweep;
    ctx.line(
        cx + needle_ang.cos() * (r * 0.55),
        cy + needle_ang.sin() * (r * 0.55),
        cx + needle_ang.cos() * (r + 3.0),
        cy + needle_ang.sin() * (r + 3.0),
        3.0,
        Color::rgba(0.98, 0.30, 0.24, 1.0),
    );
    ctx.text_center(cx - 40.0, cy - 26.0, 80.0, 30.0, &spec.gear, 26.0, Color::rgba(0.98, 0.82, 0.24, 1.0));
    ctx.text_center(cx - 56.0, cy + 8.0, 112.0, 16.0, format!("{:.0} km/h", spec.speed_kmh), 12.0, Color::rgba(0.95, 0.97, 1.0, 0.98));
    ctx.text_center(cx - 56.0, cy + 25.0, 112.0, 13.0, format!("{:.0} RPM", spec.rpm), 9.5, Color::rgba(0.76, 0.81, 0.88, 0.95));
}

/// Interactive tachometer: drag horizontally or scroll to rev engine RPM.
pub fn tachometer_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: TachometerSpec,
    mut on_rpm: impl FnMut(f32) + 'static,
) -> impl View {
    let max_rpm = spec.max_rpm.max(1000.0);
    let mut rpm = spec.rpm.clamp(0.0, max_rpm);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_tachometer(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, rect, .. }
            | CanvasPointerEvent::Drag { x, rect, .. } => {
                rpm = ((x / rect.width.max(1.0)).clamp(0.0, 1.0)) * max_rpm;
                on_rpm(rpm);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                rpm = (rpm - dy.signum() * 350.0).clamp(0.0, max_rpm);
                on_rpm(rpm);
            }
            _ => {}
        },
    )
}

/// A single radar / sonar contact blip.
#[derive(Debug, Clone)]
pub struct RadarBlip {
    pub bearing_deg: f32,
    /// Normalized distance from center (`0.0..=1.0`).
    pub range: f32,
    pub tag: String,
}

/// Visual configuration for a phosphor radar / sonar sweep scope.
#[derive(Debug, Clone)]
pub struct RadarScopeSpec {
    pub sweep_deg: f32,
    pub blips: Vec<RadarBlip>,
    pub phosphor: Color,
}

impl Default for RadarScopeSpec {
    fn default() -> Self {
        Self {
            sweep_deg: 65.0,
            blips: vec![
                RadarBlip { bearing_deg: 48.0, range: 0.62, tag: "A1".into() },
                RadarBlip { bearing_deg: 195.0, range: 0.44, tag: "B4".into() },
                RadarBlip { bearing_deg: 310.0, range: 0.78, tag: "C9".into() },
            ],
            phosphor: Color::rgba(0.18, 0.96, 0.46, 1.0),
        }
    }
}

/// Paints a circular phosphor radar scope with concentric range rings, sweep beam, and decaying blips.
pub fn paint_radar_scope(ctx: &mut DrawCtx<'_>, spec: &RadarScopeSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.04, 0.06, 0.05, 1.0), 12.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.5;
    let r = (rect.width.min(rect.height) * 0.42).max(32.0);
    let p = spec.phosphor;

    ctx.circle(cx, cy, r + 3.0, Color::rgba(0.14, 0.22, 0.17, 1.0));
    ctx.circle(cx, cy, r, Color::rgba(0.03, 0.08, 0.05, 1.0));

    // Concentric range rings + crosshairs.
    for ring_i in 1..=3 {
        let rr = r * (ring_i as f32 / 3.0);
        let mut pts = Vec::with_capacity(49);
        for s in 0..=48 {
            let a = (s as f32 / 48.0) * PI * 2.0;
            pts.push((cx + a.cos() * rr, cy + a.sin() * rr));
        }
        ctx.polyline(&pts, 1.0, Color::rgba(p.r, p.g, p.b, 0.24));
    }
    ctx.hairline(cx - r, cy, cx + r, cy, Color::rgba(p.r, p.g, p.b, 0.20));
    ctx.hairline(cx, cy - r, cx, cy + r, Color::rgba(p.r, p.g, p.b, 0.20));

    // Trailing phosphor sweep wedge + bright leading arm.
    let sweep = spec.sweep_deg.rem_euclid(360.0);
    for trail in 1..=10 {
        let ang = (sweep - trail as f32 * 3.5 - 90.0).to_radians();
        let alpha = (1.0 - trail as f32 / 11.0) * 0.28;
        ctx.line(cx, cy, cx + ang.cos() * r, cy + ang.sin() * r, 2.6, Color::rgba(p.r, p.g, p.b, alpha));
    }
    let lead_ang = (sweep - 90.0).to_radians();
    ctx.line(cx, cy, cx + lead_ang.cos() * r, cy + lead_ang.sin() * r, 2.0, p);

    // Blips with angular decay behind the sweep arm.
    for blip in &spec.blips {
        let age = (sweep - blip.bearing_deg).rem_euclid(360.0);
        let fade = (1.0 - age / 280.0).clamp(0.18, 1.0);
        let ang = (blip.bearing_deg - 90.0).to_radians();
        let dist = blip.range.clamp(0.05, 0.95) * r;
        let bx = cx + ang.cos() * dist;
        let by = cy + ang.sin() * dist;
        ctx.circle(bx, by, 5.5, Color::rgba(p.r, p.g, p.b, fade * 0.25));
        ctx.circle(bx, by, 2.8, Color::rgba(p.r, p.g, p.b, fade));
        ctx.text(bx + 7.0, by - 7.0, 28.0, 12.0, &blip.tag, 8.5, Color::rgba(0.78, 1.0, 0.84, fade.max(0.55)));
    }
}

/// Interactive radar scope: click to advance sweep +20°, scroll to rotate continuously.
pub fn radar_scope_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: RadarScopeSpec,
    mut on_sweep: impl FnMut(f32) + 'static,
) -> impl View {
    let mut sweep = spec.sweep_deg.rem_euclid(360.0);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_radar_scope(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { .. } => {
                sweep = (sweep + 20.0).rem_euclid(360.0);
                on_sweep(sweep);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                sweep = (sweep + dy.signum() * 12.0).rem_euclid(360.0);
                on_sweep(sweep);
            }
            _ => {}
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::cockpit_telemetry::{
        paint_attitude_indicator, paint_compass_tape, AttitudeSpec, CompassTapeSpec,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn cockpit_telemetry_emit_geometry() {
        let mut dl = DisplayList::default();
        let rect = Rect { x: 0.0, y: 0.0, width: 240.0, height: 220.0 };
        let mut ctx = DrawCtx::new(rect, &mut dl, None);
        paint_attitude_indicator(&mut ctx, &AttitudeSpec::default());
        paint_compass_tape(&mut ctx, &CompassTapeSpec::default());
        paint_tachometer(&mut ctx, &TachometerSpec::default());
        paint_radar_scope(&mut ctx, &RadarScopeSpec::default());
        assert!(dl.commands.len() >= 60);
    }
}
