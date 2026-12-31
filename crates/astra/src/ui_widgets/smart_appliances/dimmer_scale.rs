//! Smart Kelvin light dimmer and analog hanging / postal weigh scale with tare.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Visual configuration for a smart Kelvin light dimmer with radial glow halo.
#[derive(Debug, Clone)]
pub struct KelvinDimmerSpec {
    /// Brightness `0.0..=1.0`.
    pub brightness: f32,
    /// Color temperature in Kelvin (`2700.0..=6500.0`).
    pub kelvin: f32,
    pub label: String,
}

impl Default for KelvinDimmerSpec {
    fn default() -> Self {
        Self {
            brightness: 0.78,
            kelvin: 3200.0,
            label: "STUDIO LAMP".into(),
        }
    }
}

fn kelvin_color(kelvin: f32) -> Color {
    let t = ((kelvin - 2700.0) / (6500.0 - 2700.0)).clamp(0.0, 1.0);
    // Warm amber (2700K) -> pure white -> cool daylight blue (6500K).
    let r = 1.0 - t * 0.16;
    let g = 0.74 + t * 0.22;
    let b = 0.36 + t * 0.64;
    Color::rgba(r, g, b, 1.0)
}

/// Paints a tactile vertical smart dimmer with radial Kelvin bulb glow halo.
pub fn paint_kelvin_dimmer(ctx: &mut DrawCtx<'_>, spec: &KelvinDimmerSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 12.0);

    let b = spec.brightness.clamp(0.0, 1.0);
    let col = kelvin_color(spec.kelvin);
    let bulb_cx = rect.width * 0.34;
    let bulb_cy = rect.height * 0.50;

    // Multi-ring radial bulb glow halo.
    ctx.circle(bulb_cx, bulb_cy, 44.0, Color::rgba(col.r, col.g, col.b, 0.10 * b));
    ctx.circle(bulb_cx, bulb_cy, 30.0, Color::rgba(col.r, col.g, col.b, 0.24 * b));
    ctx.circle(bulb_cx, bulb_cy, 18.0, Color::rgba(col.r, col.g, col.b, 0.25 + 0.75 * b));

    // Vertical tactile dimmer track on the right.
    let tx = rect.width * 0.72;
    let top_y = 26.0;
    let bot_y = (rect.height - 32.0).max(top_y + 40.0);
    let th = bot_y - top_y;
    ctx.rounded_rect(tx - 12.0, top_y, 24.0, th, 12.0, Color::rgba(0.14, 0.16, 0.20, 1.0));
    let fh = (th * b).max(6.0);
    ctx.rounded_rect(tx - 12.0, bot_y - fh, 24.0, fh, 12.0, Color::rgba(col.r, col.g, col.b, 0.85));
    let thumb_y = bot_y - th * b;
    ctx.rounded_rect(tx - 15.0, thumb_y - 5.0, 30.0, 10.0, 5.0, Color::rgba(0.96, 0.97, 0.99, 1.0));

    ctx.text_center(0.0, 4.0, rect.width, 13.0, &spec.label, 9.5, Color::rgba(0.88, 0.91, 0.96, 0.95));
    ctx.text_center(0.0, rect.height - 17.0, rect.width, 14.0, format!("{:.0}%  •  {:.0}K", b * 100.0, spec.kelvin), 9.5, col);
}

/// Interactive Kelvin dimmer: drag vertically for brightness, scroll mouse wheel for color temperature.
pub fn kelvin_dimmer_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: KelvinDimmerSpec,
    mut on_change: impl FnMut(f32, f32) + 'static,
) -> impl View {
    let mut b = spec.brightness.clamp(0.0, 1.0);
    let mut k = spec.kelvin.clamp(2700.0, 6500.0);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_kelvin_dimmer(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { y, rect, .. }
            | CanvasPointerEvent::Drag { y, rect, .. } => {
                let top_y = 26.0;
                let bot_y = (rect.height - 32.0).max(top_y + 40.0);
                b = (1.0 - (y - top_y) / (bot_y - top_y)).clamp(0.0, 1.0);
                on_change(b, k);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                k = (k - dy.signum() * 250.0).clamp(2700.0, 6500.0);
                on_change(b, k);
            }
            _ => {}
        },
    )
}

/// Visual configuration for a vintage analog kitchen / postal weigh scale.
#[derive(Debug, Clone)]
pub struct AnalogScaleSpec {
    pub grams: f32,
    pub max_grams: f32,
    pub label: String,
}

impl Default for AnalogScaleSpec {
    fn default() -> Self {
        Self {
            grams: 420.0,
            max_grams: 1000.0,
            label: "POSTAL SCALE".into(),
        }
    }
}

/// Paints a retro cream-face analog postal/kitchen weigh scale with needle and gram graduations.
pub fn paint_analog_scale(ctx: &mut DrawCtx<'_>, spec: &AnalogScaleSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.09, 0.11, 1.0), 12.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.52;
    let r = (rect.width.min(rect.height) * 0.38).max(36.0);
    let frac = (spec.grams / spec.max_grams.max(1.0)).clamp(0.0, 1.0);

    // Enamel bezel + warm ivory weigh face.
    ctx.circle(cx, cy, r + 4.0, Color::rgba(0.32, 0.44, 0.40, 1.0));
    ctx.circle(cx, cy, r, Color::rgba(0.95, 0.93, 0.86, 1.0));

    let ink = Color::rgba(0.14, 0.15, 0.16, 1.0);
    for i in 0..20 {
        let ang = -PI * 0.5 + (i as f32 / 20.0) * PI * 2.0;
        let major = i % 2 == 0;
        ctx.line(
            cx + ang.cos() * (r - if major { 10.0 } else { 5.0 }),
            cy + ang.sin() * (r - if major { 10.0 } else { 5.0 }),
            cx + ang.cos() * (r - 2.0),
            cy + ang.sin() * (r - 2.0),
            if major { 2.0 } else { 1.0 },
            ink,
        );
    }

    // Crimson weigh needle + center brass cap.
    let needle_ang = -PI * 0.5 + frac * PI * 2.0;
    ctx.line(
        cx - needle_ang.cos() * (r * 0.16),
        cy - needle_ang.sin() * (r * 0.16),
        cx + needle_ang.cos() * (r * 0.80),
        cy + needle_ang.sin() * (r * 0.80),
        2.6,
        Color::rgba(0.86, 0.18, 0.18, 1.0),
    );
    ctx.circle(cx, cy, 5.5, Color::rgba(0.76, 0.62, 0.28, 1.0));

    ctx.text_center(0.0, 4.0, rect.width, 13.0, &spec.label, 9.5, Color::rgba(0.88, 0.91, 0.96, 0.95));
    ctx.text_center(0.0, rect.height - 16.0, rect.width, 14.0, format!("{:.0} g", spec.grams), 10.0, Color::rgba(0.95, 0.96, 0.98, 1.0));
}

/// Interactive analog weigh scale: drag horizontally or scroll to vary weight load.
pub fn analog_scale_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: AnalogScaleSpec,
    mut on_grams: impl FnMut(f32) + 'static,
) -> impl View {
    let max_g = spec.max_grams.max(1.0);
    let mut g = spec.grams.clamp(0.0, max_g);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_analog_scale(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, rect, .. }
            | CanvasPointerEvent::Drag { x, rect, .. } => {
                g = ((x / rect.width.max(1.0)).clamp(0.0, 1.0) * max_g).round();
                on_grams(g);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                g = (g - dy.signum() * 25.0).clamp(0.0, max_g);
                on_grams(g);
            }
            _ => {}
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::smart_appliances::{
        paint_thermostat_dial, paint_time_timer, ThermostatSpec, TimeTimerSpec,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn smart_appliances_emit_geometry() {
        let mut dl = DisplayList::default();
        let rect = Rect { x: 0.0, y: 0.0, width: 220.0, height: 220.0 };
        let mut ctx = DrawCtx::new(rect, &mut dl, None);
        paint_thermostat_dial(&mut ctx, &ThermostatSpec::default());
        paint_time_timer(&mut ctx, &TimeTimerSpec::default());
        paint_kelvin_dimmer(&mut ctx, &KelvinDimmerSpec::default());
        paint_analog_scale(&mut ctx, &AnalogScaleSpec::default());
        assert!(dl.commands.len() >= 80);
    }
}
