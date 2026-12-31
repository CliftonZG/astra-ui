//! Artificial horizon / attitude indicator and scrolling compass heading tape.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Visual configuration for an aviation artificial horizon / attitude indicator.
#[derive(Debug, Clone)]
pub struct AttitudeSpec {
    /// Pitch angle in degrees (`-45.0..=45.0`, positive = nose up).
    pub pitch_deg: f32,
    /// Roll bank angle in degrees (`-60.0..=60.0`, positive = bank right).
    pub roll_deg: f32,
    pub label: String,
}

impl Default for AttitudeSpec {
    fn default() -> Self {
        Self {
            pitch_deg: 6.0,
            roll_deg: -12.0,
            label: "ATTITUDE".into(),
        }
    }
}

/// Paints an artificial horizon with sky/ground split, pitch ladder rungs, roll arc, and aircraft reticle.
pub fn paint_attitude_indicator(ctx: &mut DrawCtx<'_>, spec: &AttitudeSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 12.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.52;
    let r = (rect.width.min(rect.height) * 0.39).max(34.0);
    let pitch = spec.pitch_deg.clamp(-45.0, 45.0);
    let roll = spec.roll_deg.clamp(-60.0, 60.0);
    let roll_rad = -roll.to_radians();
    let pitch_px = (pitch / 45.0) * (r * 0.72);

    // Outer instrument bezel + sky dome fill.
    ctx.circle(cx, cy, r + 4.0, Color::rgba(0.22, 0.24, 0.28, 1.0));
    ctx.circle(cx, cy, r, Color::rgba(0.11, 0.38, 0.68, 1.0));

    // Ground hemisphere approximated with clipped horizontal earth chords rotated by roll.
    let (cr, sr) = (roll_rad.cos(), roll_rad.sin());
    let ground_col = Color::rgba(0.42, 0.27, 0.14, 1.0);
    let bands = 16;
    for b in 0..bands {
        let local_y = pitch_px + (b as f32 / bands as f32) * (r * 1.4);
        if local_y >= r - 2.0 {
            continue;
        }
        let clamped_y = local_y.clamp(-r + 2.0, r - 2.0);
        let half_chord = (r * r - clamped_y * clamped_y).max(0.0).sqrt();
        let x0 = cx + (-half_chord) * cr - clamped_y * sr;
        let y0 = cy + (-half_chord) * sr + clamped_y * cr;
        let x1 = cx + half_chord * cr - clamped_y * sr;
        let y1 = cy + half_chord * sr + clamped_y * cr;
        ctx.line(x0, y0, x1, y1, (r * 1.4 / bands as f32) + 1.5, ground_col);
    }

    // Horizon line & pitch ladder rungs (-20, -10, +10, +20 deg).
    for deg in [-20.0_f32, -10.0, 0.0, 10.0, 20.0] {
        let ly = pitch_px - (deg / 45.0) * (r * 0.72);
        if ly.abs() > r * 0.78 {
            continue;
        }
        let half = if deg == 0.0 {
            (r * r - ly * ly).max(0.0).sqrt()
        } else if (deg as i32) % 20 == 0 {
            r * 0.34
        } else {
            r * 0.20
        };
        let x0 = cx - half * cr - ly * sr;
        let y0 = cy - half * sr + ly * cr;
        let x1 = cx + half * cr - ly * sr;
        let y1 = cy + half * sr + ly * cr;
        ctx.line(x0, y0, x1, y1, if deg == 0.0 { 2.2 } else { 1.4 }, Color::rgba(0.95, 0.97, 1.0, 0.92));
    }

    // Clean outer bezel ring covering chord edges + upper roll bank scale ticks (-60..+60 deg).
    let mut ring_pts = Vec::with_capacity(65);
    for i in 0..=64 {
        let a = (i as f32 / 64.0) * PI * 2.0;
        ring_pts.push((cx + a.cos() * (r + 2.0), cy + a.sin() * (r + 2.0)));
    }
    ctx.polyline(&ring_pts, 6.0, Color::rgba(0.22, 0.24, 0.28, 1.0));

    for &deg in &[-60.0_f32, -45.0, -30.0, -15.0, 0.0, 15.0, 30.0, 45.0, 60.0] {
        let ang = -PI * 0.5 + deg.to_radians();
        let inner = r - if deg == 0.0 { 9.0 } else { 6.0 };
        ctx.line(
            cx + ang.cos() * inner,
            cy + ang.sin() * inner,
            cx + ang.cos() * (r - 1.0),
            cy + ang.sin() * (r - 1.0),
            if deg == 0.0 { 2.4 } else { 1.3 },
            Color::rgba(0.96, 0.97, 1.0, 0.9),
        );
    }

    // Fixed central yellow aircraft wings reticle.
    let wing = Color::rgba(0.98, 0.80, 0.16, 1.0);
    ctx.line(cx - r * 0.44, cy, cx - r * 0.14, cy, 3.2, wing);
    ctx.line(cx + r * 0.14, cy, cx + r * 0.44, cy, 3.2, wing);
    ctx.circle(cx, cy, 3.2, wing);

    ctx.text_center(0.0, 3.0, rect.width, 13.0, &spec.label, 9.5, Color::rgba(0.90, 0.93, 0.97, 0.95));
    let info = format!("P {:+.0}°  R {:+.0}°", pitch, roll);
    ctx.text_center(0.0, rect.height - 15.0, rect.width, 13.0, info, 9.5, wing);
}

/// Interactive artificial horizon: drag horizontally to bank (roll) and vertically to pitch.
pub fn attitude_indicator_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: AttitudeSpec,
    mut on_change: impl FnMut(f32, f32) + 'static,
) -> impl View {
    let mut pitch = spec.pitch_deg;
    let mut roll = spec.roll_deg;
    let mut last_pt: Option<(f32, f32)> = None;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_attitude_indicator(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, y, .. } => last_pt = Some((x, y)),
            CanvasPointerEvent::Drag { x, y, .. } => {
                if let Some((px, py)) = last_pt {
                    roll = (roll + (x - px) * 0.45).clamp(-60.0, 60.0);
                    pitch = (pitch - (y - py) * 0.35).clamp(-45.0, 45.0);
                    on_change(pitch, roll);
                }
                last_pt = Some((x, y));
            }
            CanvasPointerEvent::Up { .. } => last_pt = None,
            _ => {}
        },
    )
}

/// Visual configuration for a scrolling horizontal compass heading tape.
#[derive(Debug, Clone)]
pub struct CompassTapeSpec {
    /// Current heading in degrees (`0.0..360.0`).
    pub heading_deg: f32,
    /// Optional autopilot / waypoint heading bug in degrees.
    pub bug_deg: Option<f32>,
    pub accent: Color,
}

impl Default for CompassTapeSpec {
    fn default() -> Self {
        Self {
            heading_deg: 42.0,
            bug_deg: Some(60.0),
            accent: Color::rgba(0.24, 0.90, 0.62, 1.0),
        }
    }
}

fn cardinal_label(deg: i32) -> Option<&'static str> {
    match deg.rem_euclid(360) {
        0 => Some("N"),
        45 => Some("NE"),
        90 => Some("E"),
        135 => Some("SE"),
        180 => Some("S"),
        225 => Some("SW"),
        270 => Some("W"),
        315 => Some("NW"),
        _ => None,
    }
}

/// Paints a scrolling aviation compass heading tape with cardinal labels, lubber line, and bug marker.
pub fn paint_compass_tape(ctx: &mut DrawCtx<'_>, spec: &CompassTapeSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.08, 0.10, 1.0), 8.0);

    let hdg = spec.heading_deg.rem_euclid(360.0);
    let cx = rect.width * 0.5;
    let px_per_deg = 3.2;
    let visible_span = ((rect.width * 0.5) / px_per_deg).ceil() as i32 + 5;
    let base_deg = (hdg / 5.0).floor() as i32 * 5;

    let tick_base_y = rect.height - 8.0;
    for offset in (-visible_span..=visible_span).step_by(5) {
        let d = base_deg + offset;
        let diff = (d as f32 - hdg + 540.0).rem_euclid(360.0) - 180.0;
        let tx = cx + diff * px_per_deg;
        if tx < 8.0 || tx > rect.width - 8.0 {
            continue;
        }
        let norm_d = d.rem_euclid(360);
        let major = norm_d % 15 == 0;
        let tick_h = if major { 12.0 } else { 6.0 };
        ctx.hairline(tx, tick_base_y - tick_h, tx, tick_base_y, Color::rgba(0.75, 0.80, 0.86, if major { 0.9 } else { 0.5 }));
        if let Some(card) = cardinal_label(norm_d) {
            ctx.text_center(tx - 16.0, 23.0, 32.0, 14.0, card, 10.5, spec.accent);
        } else if norm_d % 30 == 0 {
            ctx.text_center(tx - 18.0, 23.0, 36.0, 14.0, format!("{norm_d:03}"), 9.0, Color::rgba(0.82, 0.86, 0.92, 0.90));
        }
    }

    // Waypoint heading bug marker.
    if let Some(bug) = spec.bug_deg {
        let diff = (bug.rem_euclid(360.0) - hdg + 540.0).rem_euclid(360.0) - 180.0;
        let bx = cx + diff * px_per_deg;
        if bx >= 10.0 && bx <= rect.width - 10.0 {
            ctx.rounded_rect(bx - 5.0, tick_base_y - 16.0, 10.0, 6.0, 2.0, Color::rgba(0.96, 0.36, 0.86, 0.95));
        }
    }

    // Center boxed heading readout + lubber line.
    ctx.rounded_rect(cx - 34.0, 3.0, 68.0, 17.0, 4.0, Color::rgba(0.14, 0.16, 0.20, 1.0));
    ctx.text_center(cx - 34.0, 3.0, 68.0, 17.0, format!("{:03.0}°", hdg), 11.0, Color::rgba(0.98, 0.84, 0.24, 1.0));
    ctx.line(cx, 20.0, cx, rect.height - 2.0, 2.0, Color::rgba(0.98, 0.82, 0.22, 0.95));
}

/// Interactive compass heading tape: drag horizontally or scroll to slew heading.
pub fn compass_tape_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: CompassTapeSpec,
    mut on_heading: impl FnMut(f32) + 'static,
) -> impl View {
    let mut hdg = spec.heading_deg.rem_euclid(360.0);
    let mut last_x: Option<f32> = None;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_compass_tape(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, .. } => last_x = Some(x),
            CanvasPointerEvent::Drag { x, .. } => {
                if let Some(px) = last_x {
                    hdg = (hdg - (x - px) * 0.35).rem_euclid(360.0);
                    on_heading(hdg);
                }
                last_x = Some(x);
            }
            CanvasPointerEvent::Up { .. } => last_x = None,
            CanvasPointerEvent::Wheel { dy, .. } => {
                hdg = (hdg + dy.signum() * 5.0).rem_euclid(360.0);
                on_heading(hdg);
            }
            _ => {}
        },
    )
}
