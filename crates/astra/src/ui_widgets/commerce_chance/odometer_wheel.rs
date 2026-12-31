//! Mechanical rolling odometer strip and colorful prize / decision wheel spinner.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Visual configuration for a mechanical rolling odometer counter (`00000.0`).
#[derive(Debug, Clone)]
pub struct OdometerSpec {
    /// Reading in tenths (e.g. `12845.6` -> `1 2 8 4 5 | 6`).
    pub value: f32,
    pub unit: String,
}

impl Default for OdometerSpec {
    fn default() -> Self {
        Self {
            value: 42819.6,
            unit: "KM".into(),
        }
    }
}

/// Paints a recessed 6-drum mechanical odometer with a contrasting white/red tenths wheel.
pub fn paint_odometer(ctx: &mut DrawCtx<'_>, spec: &OdometerSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.07, 0.08, 0.10, 1.0), 10.0);

    let tenths = (spec.value.max(0.0) * 10.0).round() as u64;
    let digits = [
        ((tenths / 100_000) % 10) as u8,
        ((tenths / 10_000) % 10) as u8,
        ((tenths / 1_000) % 10) as u8,
        ((tenths / 100) % 10) as u8,
        ((tenths / 10) % 10) as u8,
        (tenths % 10) as u8,
    ];

    let pad = 10.0;
    let gap = 4.0;
    let unit_w = 34.0;
    let avail_w = (rect.width - pad * 2.0 - unit_w - gap * 5.0).max(96.0);
    let dw = avail_w / 6.0;
    let dh = (rect.height - pad * 2.0).max(36.0);

    for (i, &d) in digits.iter().enumerate() {
        let x = pad + i as f32 * (dw + gap);
        let is_tenths = i == 5;
        let bg = if is_tenths { Color::rgba(0.92, 0.91, 0.88, 1.0) } else { Color::rgba(0.14, 0.15, 0.18, 1.0) };
        let fg = if is_tenths { Color::rgba(0.84, 0.18, 0.18, 1.0) } else { Color::rgba(0.96, 0.96, 0.94, 1.0) };
        ctx.rounded_rect(x, pad, dw, dh, 4.0, bg);
        ctx.rounded_rect(x, pad, dw, dh * 0.22, 3.0, Color::rgba(0.0, 0.0, 0.0, 0.26));
        ctx.rounded_rect(x, pad + dh * 0.78, dw, dh * 0.22, 3.0, Color::rgba(0.0, 0.0, 0.0, 0.26));
        ctx.text_center(x, pad + dh * 0.18, dw, dh * 0.64, d.to_string(), (dh * 0.52).clamp(14.0, 26.0), fg);
    }
    ctx.text_center(rect.width - unit_w - 6.0, pad + dh * 0.30, unit_w, 16.0, &spec.unit, 10.5, Color::rgba(0.84, 0.88, 0.94, 0.92));
}

/// Interactive mechanical odometer: click to add +0.7, scroll to roll forward/backward.
pub fn odometer_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: OdometerSpec,
    mut on_change: impl FnMut(f32) + 'static,
) -> impl View {
    let mut val = spec.value.max(0.0);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_odometer(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { .. } => {
                val += 0.7;
                on_change(val);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                val = (val - dy.signum() * 1.3).max(0.0);
                on_change(val);
            }
            _ => {}
        },
    )
}

/// Visual configuration for a colorful radial prize / decision wheel spinner.
#[derive(Debug, Clone)]
pub struct PrizeWheelSpec {
    pub wedges: Vec<String>,
    /// Current wheel rotation in degrees.
    pub angle_deg: f32,
}

impl Default for PrizeWheelSpec {
    fn default() -> Self {
        Self {
            wedges: vec![
                "2X".into(),
                "FREE".into(),
                "50%".into(),
                "SPIN".into(),
                "VIP".into(),
                "10%".into(),
                "GOLD".into(),
                "GIFT".into(),
            ],
            angle_deg: 22.0,
        }
    }
}

/// Paints a multi-wedge colorful prize wheel with outer brass pegs and top red flapper pointer.
pub fn paint_prize_wheel(ctx: &mut DrawCtx<'_>, spec: &PrizeWheelSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 12.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.52;
    let r = (rect.width.min(rect.height) * 0.40).max(38.0);
    let n = spec.wedges.len().max(2);
    let palette = [
        Color::rgba(0.92, 0.28, 0.30, 1.0),
        Color::rgba(0.96, 0.60, 0.18, 1.0),
        Color::rgba(0.24, 0.78, 0.52, 1.0),
        Color::rgba(0.22, 0.58, 0.94, 1.0),
        Color::rgba(0.64, 0.38, 0.92, 1.0),
        Color::rgba(0.92, 0.34, 0.66, 1.0),
    ];

    // Outer metallic rim.
    ctx.circle(cx, cy, r + 5.0, Color::rgba(0.86, 0.72, 0.32, 1.0));

    let base_rad = spec.angle_deg.to_radians();
    let step_rad = (PI * 2.0) / n as f32;
    for (i, lbl) in spec.wedges.iter().enumerate() {
        let col = palette[i % palette.len()];
        let a0 = base_rad + i as f32 * step_rad;
        // Fill wedge with tight radial spokes.
        for sub in 0..8 {
            let a = a0 + ((sub as f32 + 0.5) / 8.0) * step_rad;
            ctx.line(cx, cy, cx + a.cos() * r, cy + a.sin() * r, (r * step_rad / 7.5).max(3.0), col);
        }
        // Wedge divider spoke + outer brass peg + centered label.
        ctx.hairline(cx, cy, cx + a0.cos() * r, cy + a0.sin() * r, Color::rgba(0.08, 0.09, 0.11, 0.65));
        ctx.circle(cx + a0.cos() * (r - 2.0), cy + a0.sin() * (r - 2.0), 2.5, Color::rgba(0.98, 0.92, 0.62, 1.0));
        let mid = a0 + step_rad * 0.5;
        let lx = cx + mid.cos() * (r * 0.64);
        let ly = cy + mid.sin() * (r * 0.64);
        ctx.text_center(lx - 18.0, ly - 6.0, 36.0, 12.0, lbl, 9.0, Color::rgba(1.0, 1.0, 1.0, 0.98));
    }

    // Center hub + top red flapper pointer.
    ctx.circle(cx, cy, 12.0, Color::rgba(0.14, 0.16, 0.20, 1.0));
    ctx.circle(cx, cy, 7.0, Color::rgba(0.96, 0.80, 0.28, 1.0));
    ctx.rounded_rect(cx - 5.0, cy - r - 9.0, 10.0, 16.0, 3.0, Color::rgba(0.96, 0.22, 0.22, 1.0));
}

/// Interactive prize wheel: click or scroll to spin the wheel.
pub fn prize_wheel_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: PrizeWheelSpec,
    mut on_spin: impl FnMut(f32) + 'static,
) -> impl View {
    let mut ang = spec.angle_deg;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_prize_wheel(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { .. } => {
                ang = (ang + 57.0) % 360.0;
                on_spin(ang);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                ang = (ang - dy.signum() * 18.0).rem_euclid(360.0);
                on_spin(ang);
            }
            _ => {}
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::commerce_chance::{
        paint_payment_card, paint_scratch_card, PaymentCardSpec, ScratchCardSpec,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn commerce_chance_emit_geometry() {
        let mut dl = DisplayList::default();
        let rect = Rect { x: 0.0, y: 0.0, width: 300.0, height: 180.0 };
        let mut ctx = DrawCtx::new(rect, &mut dl, None);
        paint_payment_card(&mut ctx, &PaymentCardSpec::default());
        paint_scratch_card(&mut ctx, &ScratchCardSpec::default());
        paint_odometer(&mut ctx, &OdometerSpec::default());
        paint_prize_wheel(&mut ctx, &PrizeWheelSpec::default());
        assert!(dl.commands.len() >= 100);
    }
}
