//! Linear/motorized channel faders, segmented LED peak-hold meters, and vintage analog VU meters.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Configuration for a linear studio mixer channel fader.
#[derive(Debug, Clone)]
pub struct ChannelFaderSpec {
    pub label: String,
    /// Normalized fader throw in `0.0..=1.0` (`0.75` ≈ `0 dB` unity gain).
    pub value: f32,
    /// Optional live stereo peak levels `(left, right)` in `0.0..=1.0`.
    pub meter_lr: (f32, f32),
    pub peak_hold: f32,
    pub muted: bool,
    pub accent: Color,
}

impl Default for ChannelFaderSpec {
    fn default() -> Self {
        Self {
            label: "CH 1".into(),
            value: 0.75,
            meter_lr: (0.62, 0.58),
            peak_hold: 0.74,
            muted: false,
            accent: Color::rgba(0.28, 0.85, 0.52, 1.0),
        }
    }
}

/// Converts normalized fader position `0.0..=1.0` to approximate studio dB (`-inf` to `+12 dB`).
#[must_use]
pub fn fader_to_db(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.01 {
        -60.0
    } else if t <= 0.75 {
        -60.0 + (t / 0.75) * 60.0
    } else {
        ((t - 0.75) / 0.25) * 12.0
    }
}

/// Paints a vertical recessed channel fader with dB scale ticks, metallic cap, and stereo LED strip.
pub fn paint_channel_fader(ctx: &mut DrawCtx<'_>, spec: &ChannelFaderSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.11, 0.12, 0.15, 1.0), 8.0);
    let top_pad = 12.0;
    let bot_pad = 24.0;
    let track_h = (rect.height - top_pad - bot_pad).max(40.0);
    let slot_x = rect.width * 0.42;

    // dB tick marks on left side of slot.
    let db_marks: &[(f32, &str)] = &[
        (1.0, "+12"),
        (0.75, "0"),
        (0.55, "-6"),
        (0.38, "-12"),
        (0.20, "-24"),
        (0.04, "-∞"),
    ];
    for &(frac, lbl) in db_marks {
        let y = top_pad + track_h * (1.0 - frac);
        let tick_w = if lbl == "0" { 8.0 } else { 5.0 };
        let col = if lbl == "0" {
            Color::rgba(0.95, 0.78, 0.28, 0.9)
        } else {
            Color::rgba(0.65, 0.68, 0.74, 0.65)
        };
        ctx.line(slot_x - 10.0 - tick_w, y, slot_x - 10.0, y, 1.2, col);
        ctx.text(2.0, y - 6.0, (slot_x - 18.0).max(16.0), 12.0, lbl, 8.5, col);
    }

    // Recessed dark fader track slot.
    ctx.rounded_rect(slot_x - 3.0, top_pad, 6.0, track_h, 3.0, Color::rgba(0.04, 0.05, 0.07, 1.0));

    // Integrated stereo LED meter bar to the right of the slot.
    let meter_x = slot_x + 14.0;
    let segs = 14usize;
    let seg_h = (track_h / segs as f32) - 1.5;
    for ch in 0..2 {
        let lvl = if spec.muted {
            0.0
        } else if ch == 0 {
            spec.meter_lr.0.clamp(0.0, 1.0)
        } else {
            spec.meter_lr.1.clamp(0.0, 1.0)
        };
        let bx = meter_x + ch as f32 * 6.0;
        for s in 0..segs {
            let f = (s as f32 + 0.5) / segs as f32;
            let sy = top_pad + track_h * (1.0 - (s + 1) as f32 / segs as f32);
            let lit = f <= lvl || (!spec.muted && (f - spec.peak_hold).abs() < (0.6 / segs as f32));
            let base = if f > 0.85 {
                Color::rgba(0.94, 0.24, 0.26, 1.0)
            } else if f > 0.68 {
                Color::rgba(0.96, 0.72, 0.18, 1.0)
            } else {
                spec.accent
            };
            let col = if lit {
                base
            } else {
                Color::rgba(base.r, base.g, base.b, 0.14)
            };
            ctx.rounded_rect(bx, sy, 4.5, seg_h.max(1.5), 1.0, col);
        }
    }

    // Sculpted metallic fader cap + center scribe line.
    let cap_w = 24.0;
    let cap_h = 30.0;
    let cap_y = top_pad + track_h * (1.0 - spec.value.clamp(0.0, 1.0)) - cap_h * 0.5;
    ctx.rounded_rect(slot_x - cap_w * 0.5, cap_y, cap_w, cap_h, 4.0, Color::rgba(0.62, 0.64, 0.68, 1.0));
    ctx.rounded_rect(slot_x - cap_w * 0.5 + 2.0, cap_y + 4.0, cap_w - 4.0, cap_h - 8.0, 2.0, Color::rgba(0.76, 0.78, 0.82, 1.0));
    ctx.rounded_rect(slot_x - cap_w * 0.5 + 2.0, cap_y + cap_h * 0.5 - 1.0, cap_w - 4.0, 2.0, 1.0, Color::rgba(0.12, 0.13, 0.16, 1.0));

    ctx.text_center(0.0, rect.height - 19.0, rect.width, 16.0, &spec.label, 10.0, Color::rgba(0.92, 0.94, 0.97, 0.98));
}

/// Interactive linear channel fader supporting click, vertical drag, and mouse wheel.
pub fn channel_fader_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: ChannelFaderSpec,
    mut on_change: impl FnMut(f32) + 'static,
) -> impl View {
    let mut cur = spec.value.clamp(0.0, 1.0);
    interactive_canvas_view(
        id,
        size.0.max(70.0),
        size.1.max(140.0),
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_channel_fader(&mut ctx, &spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { y, rect, .. }
            | CanvasPointerEvent::Drag { y, rect, .. } => {
                let top = 12.0;
                let track_h = (rect.height - top - 24.0).max(1.0);
                cur = (1.0 - (y - top) / track_h).clamp(0.0, 1.0);
                on_change(cur);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                cur = (cur - dy * 0.0015).clamp(0.0, 1.0);
                on_change(cur);
            }
            _ => {}
        },
    )
}

/// Standalone segmented LED peak-hold bar meter.
#[derive(Debug, Clone, Copy)]
pub struct LedMeterSpec {
    pub level: f32,
    pub peak_hold: f32,
    pub segments: usize,
}

/// Paints a vertical green → amber → red LED ladder with sticky peak-hold segment.
pub fn paint_led_meter(ctx: &mut DrawCtx<'_>, spec: LedMeterSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.09, 0.11, 1.0), 6.0);
    let n = spec.segments.max(6);
    let pad = 4.0;
    let inner_h = (rect.height - pad * 2.0).max(12.0);
    let seg_h = (inner_h / n as f32 - 2.0).max(1.5);
    let lvl = spec.level.clamp(0.0, 1.0);
    let hold = spec.peak_hold.clamp(0.0, 1.0);

    for i in 0..n {
        let f = (i as f32 + 0.5) / n as f32;
        let y = pad + inner_h * (1.0 - (i + 1) as f32 / n as f32);
        let lit = f <= lvl || (f - hold).abs() < (0.6 / n as f32);
        let base = if f > 0.85 {
            Color::rgba(0.95, 0.24, 0.24, 1.0)
        } else if f > 0.65 {
            Color::rgba(0.96, 0.74, 0.18, 1.0)
        } else {
            Color::rgba(0.22, 0.88, 0.46, 1.0)
        };
        let col = if lit { base } else { Color::rgba(base.r, base.g, base.b, 0.14) };
        ctx.rounded_rect(pad, y, (rect.width - pad * 2.0).max(4.0), seg_h, 1.5, col);
    }
}

/// Vintage warm-backlit analog VU meter (`-20` to `+3 dB`).
#[derive(Debug, Clone)]
pub struct AnalogVuSpec {
    /// Normalized deflection in `0.0..=1.0` (`0.72` = `0 VU`, `1.0` = `+3 dB`).
    pub level: f32,
    pub label: String,
}

/// Paints a classic cream/amber backlit analog VU needle meter with red overload zone.
pub fn paint_analog_vu_meter(ctx: &mut DrawCtx<'_>, spec: &AnalogVuSpec) {
    let rect = ctx.rect;
    // Outer dark housing + warm backlit cream window.
    ctx.clear(Color::rgba(0.12, 0.12, 0.14, 1.0), 8.0);
    ctx.rounded_rect(6.0, 6.0, rect.width - 12.0, rect.height - 12.0, 5.0, Color::rgba(0.96, 0.90, 0.74, 1.0));

    let cx = rect.width * 0.5;
    let cy = rect.height * 1.10;
    let r = (rect.width * 0.46).min(rect.height * 0.88);
    let a_start = -PI * 0.74;
    let a_span = PI * 0.48;

    let ticks: &[(f32, &str, bool)] = &[
        (0.0, "-20", false),
        (0.22, "-10", false),
        (0.42, "-7", false),
        (0.58, "-3", false),
        (0.72, "0", false),
        (0.86, "+1", true),
        (1.0, "+3", true),
    ];
    for &(frac, lbl, is_red) in ticks {
        let a = a_start + frac * a_span;
        let col = if is_red {
            Color::rgba(0.84, 0.18, 0.18, 1.0)
        } else {
            Color::rgba(0.18, 0.16, 0.14, 1.0)
        };
        ctx.line(cx + a.cos() * (r * 0.82), cy + a.sin() * (r * 0.82), cx + a.cos() * (r * 0.94), cy + a.sin() * (r * 0.94), if is_red { 2.2 } else { 1.4 }, col);
        ctx.text(cx + a.cos() * (r * 0.68) - 14.0, cy + a.sin() * (r * 0.68) - 6.0, 28.0, 12.0, lbl, 9.0, col);
    }

    ctx.text(cx - 24.0, rect.height * 0.56, 48.0, 18.0, &spec.label, 14.0, Color::rgba(0.22, 0.18, 0.14, 0.85));

    // Damped VU needle.
    let na = a_start + spec.level.clamp(0.0, 1.0) * a_span;
    ctx.line(
        cx + na.cos() * (r * 0.18),
        cy + na.sin() * (r * 0.18),
        cx + na.cos() * (r * 0.92),
        cy + na.sin() * (r * 0.92),
        2.0,
        Color::rgba(0.14, 0.12, 0.12, 1.0),
    );
    ctx.circle(cx, rect.height - 6.0, 12.0, Color::rgba(0.14, 0.14, 0.16, 1.0));
}
