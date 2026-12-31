//! 7-segment LED display, split-flap flip clock, bat-handle toggle switch, MPC pad grid,
//! hardware DIP switch bank, and synth pitch/mod wheels.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;

/// Bitmask for 7 segments: bit 0=top, 1=top-right, 2=bot-right, 3=bottom, 4=bot-left, 5=top-left, 6=mid.
fn seven_seg_mask(ch: char) -> u8 {
    match ch {
        '0' => 0b011_1111,
        '1' => 0b000_0110,
        '2' => 0b101_1011,
        '3' => 0b100_1111,
        '4' => 0b110_0110,
        '5' => 0b110_1101,
        '6' => 0b111_1101,
        '7' => 0b000_0111,
        '8' => 0b111_1111,
        '9' => 0b110_1111,
        '-' => 0b100_0000,
        _ => 0,
    }
}

/// Paints a retro 7-segment LED readout (digits `0-9`, `:`, `-`, `.`) with faint ghost segments.
pub fn paint_seven_segment_display(ctx: &mut DrawCtx<'_>, text: &str, color: Color) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.05, 0.06, 0.07, 1.0), 6.0);
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let pad = 8.0;
    let slot_w = ((rect.width - pad * 2.0) / chars.len() as f32).max(10.0);
    let h = (rect.height - pad * 2.0).max(16.0);
    let t = (h * 0.11).clamp(2.0, 5.0);
    let ghost = Color::rgba(color.r, color.g, color.b, 0.10);

    for (idx, &ch) in chars.iter().enumerate() {
        let x0 = pad + idx as f32 * slot_w + slot_w * 0.14;
        let w = (slot_w * 0.72).max(6.0);
        let y0 = pad;
        let mid = y0 + h * 0.5;
        if ch == ':' {
            ctx.circle(x0 + w * 0.5, y0 + h * 0.30, t * 0.6, color);
            ctx.circle(x0 + w * 0.5, y0 + h * 0.70, t * 0.6, color);
            continue;
        }
        if ch == '.' {
            ctx.circle(x0 + w * 0.5, y0 + h - t, t * 0.6, color);
            continue;
        }
        let mask = seven_seg_mask(ch);
        let segs: [(f32, f32, f32, f32); 7] = [
            (x0 + t, y0, w - t * 2.0, t),                          // top
            (x0 + w - t, y0 + t, t, h * 0.5 - t * 1.5),            // top-right
            (x0 + w - t, mid + t * 0.5, t, h * 0.5 - t * 1.5),     // bot-right
            (x0 + t, y0 + h - t, w - t * 2.0, t),                  // bottom
            (x0, mid + t * 0.5, t, h * 0.5 - t * 1.5),             // bot-left
            (x0, y0 + t, t, h * 0.5 - t * 1.5),                    // top-left
            (x0 + t, mid - t * 0.5, w - t * 2.0, t),               // middle
        ];
        for (bit, &(sx, sy, sw, sh)) in segs.iter().enumerate() {
            let col = if (mask & (1 << bit)) != 0 { color } else { ghost };
            ctx.rounded_rect(sx, sy, sw.max(1.0), sh.max(1.0), 1.5, col);
        }
    }
}

/// Paints a mechanical split-flap flip-clock card sequence (e.g. `&["12", "45", "09"]`).
pub fn paint_flip_clock(ctx: &mut DrawCtx<'_>, cards: &[&str]) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.09, 0.11, 1.0), 8.0);
    if cards.is_empty() {
        return;
    }
    let gap = 8.0;
    let pad = 8.0;
    let card_w = ((rect.width - pad * 2.0 - gap * (cards.len().saturating_sub(1) as f32)) / cards.len() as f32).max(24.0);
    let card_h = (rect.height - pad * 2.0).max(28.0);

    for (i, &lbl) in cards.iter().enumerate() {
        let x = pad + i as f32 * (card_w + gap);
        let y = pad;
        ctx.rounded_rect(x, y, card_w, card_h, 6.0, Color::rgba(0.16, 0.17, 0.20, 1.0));
        ctx.rounded_rect(x, y + card_h * 0.5, card_w, card_h * 0.5, 4.0, Color::rgba(0.13, 0.14, 0.17, 1.0));
        ctx.text_center(x, y, card_w, card_h, lbl, (card_h * 0.52).clamp(14.0, 32.0), Color::rgba(0.96, 0.96, 0.94, 1.0));
        // Mechanical center split seam + hinge pins.
        ctx.rounded_rect(x, y + card_h * 0.5 - 1.0, card_w, 2.0, 0.0, Color::rgba(0.04, 0.04, 0.05, 0.95));
    }
}

/// Paints a physical metallic bat-handle toggle switch with status LED.
pub fn paint_bat_toggle(ctx: &mut DrawCtx<'_>, on: bool, label: &str, led_color: Color) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.12, 0.13, 0.16, 1.0), 8.0);
    let cx = rect.width * 0.5;
    let cy = rect.height * 0.48;
    let led = if on { led_color } else { Color::rgba(led_color.r, led_color.g, led_color.b, 0.18) };
    ctx.circle(cx, 12.0, 4.0, led);
    // Threaded metallic hex bushing.
    ctx.circle(cx, cy, 14.0, Color::rgba(0.58, 0.60, 0.65, 1.0));
    ctx.circle(cx, cy, 9.0, Color::rgba(0.16, 0.17, 0.20, 1.0));
    // Bat handle angled up (ON) or down (OFF).
    let tip_y = if on { cy - 18.0 } else { cy + 18.0 };
    ctx.line(cx, cy, cx, tip_y, 5.5, Color::rgba(0.82, 0.84, 0.88, 1.0));
    ctx.circle(cx, tip_y, 5.5, Color::rgba(0.88, 0.90, 0.94, 1.0));
    ctx.text_center(0.0, rect.height - 16.0, rect.width, 14.0, label, 9.5, Color::rgba(0.90, 0.92, 0.96, 0.95));
}

/// Interactive bat-handle toggle switch: click to flip.
pub fn bat_toggle_view(
    id: impl Into<String>,
    on: bool,
    label: impl Into<String>,
    led_color: Color,
    mut on_toggle: impl FnMut() + 'static,
) -> impl View {
    let label = label.into();
    interactive_canvas_view(
        id,
        64.0,
        92.0,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_bat_toggle(&mut ctx, on, &label, led_color);
        },
        move |ev| {
            if matches!(ev, CanvasPointerEvent::Down { .. }) {
                on_toggle();
            }
        },
    )
}

/// Paints an illuminated MPC / Launchpad velocity pad grid (`rows x cols`).
pub fn paint_pad_grid(ctx: &mut DrawCtx<'_>, rows: usize, cols: usize, velocities: &[f32], accent: Color) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.10, 0.11, 0.13, 1.0), 8.0);
    let r = rows.max(1);
    let c = cols.max(1);
    let pad = 8.0;
    let gap = 6.0;
    let pw = ((rect.width - pad * 2.0 - gap * (c.saturating_sub(1) as f32)) / c as f32).max(16.0);
    let ph = ((rect.height - pad * 2.0 - gap * (r.saturating_sub(1) as f32)) / r as f32).max(16.0);

    for row in 0..r {
        for col in 0..c {
            let idx = row * c + col;
            let vel = velocities.get(idx).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let x = pad + col as f32 * (pw + gap);
            let y = pad + row as f32 * (ph + gap);
            let rim = Color::rgba(accent.r, accent.g, accent.b, 0.25 + vel * 0.75);
            ctx.rounded_rect(x, y, pw, ph, 6.0, rim);
            ctx.rounded_rect(
                x + 2.5,
                y + 2.5,
                (pw - 5.0).max(4.0),
                (ph - 5.0).max(4.0),
                4.0,
                Color::rgba(0.14 + accent.r * vel * 0.34, 0.15 + accent.g * vel * 0.34, 0.18 + accent.b * vel * 0.34, 1.0),
            );
            ctx.text_center(x, y, pw, ph, format!("P{}", idx + 1), 11.0, Color::rgba(0.98, 0.98, 1.0, 0.98));
        }
    }
}

/// Interactive MPC/Launchpad pad grid: click any pad to trigger/toggle it.
pub fn pad_grid_view(
    id: impl Into<String>,
    size: (f32, f32),
    dims: (usize, usize),
    velocities: Vec<f32>,
    accent: Color,
    mut on_pad: impl FnMut(usize) + 'static,
) -> impl View {
    let (rows, cols) = (dims.0.max(1), dims.1.max(1));
    interactive_canvas_view(
        id,
        size.0.max(120.0),
        size.1.max(80.0),
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_pad_grid(&mut ctx, rows, cols, &velocities, accent);
        },
        move |ev| {
            if let CanvasPointerEvent::Down { x, y, rect } = ev {
                let c = ((x / rect.width.max(1.0)) * cols as f32).floor() as usize;
                let r = ((y / rect.height.max(1.0)) * rows as f32).floor() as usize;
                on_pad(r.min(rows - 1) * cols + c.min(cols - 1));
            }
        },
    )
}

/// Paints a classic red hardware DIP switch bank.
pub fn paint_dip_switch_bank(ctx: &mut DrawCtx<'_>, bits: &[bool]) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.74, 0.18, 0.18, 1.0), 6.0);
    if bits.is_empty() {
        return;
    }
    let pad = 8.0;
    let slot_w = ((rect.width - pad * 2.0) / bits.len() as f32).max(12.0);
    let slot_h = (rect.height - 26.0).max(20.0);
    for (i, &on) in bits.iter().enumerate() {
        let sx = pad + i as f32 * slot_w + slot_w * 0.2;
        let sw = (slot_w * 0.6).max(6.0);
        ctx.rounded_rect(sx, 10.0, sw, slot_h, 2.0, Color::rgba(0.14, 0.14, 0.16, 1.0));
        let nub_y = if on { 12.0 } else { 10.0 + slot_h * 0.5 };
        ctx.rounded_rect(sx + 1.0, nub_y, (sw - 2.0).max(4.0), slot_h * 0.45, 1.5, Color::rgba(0.95, 0.95, 0.94, 1.0));
        ctx.text(pad + i as f32 * slot_w, rect.height - 14.0, slot_w, 12.0, format!("{}", i + 1), 9.0, Color::rgba(0.96, 0.96, 0.96, 0.9));
    }
}

/// Interactive DIP switch bank: click any lane to flip its bit.
pub fn dip_switch_bank_view(
    id: impl Into<String>,
    size: (f32, f32),
    bits: Vec<bool>,
    mut on_flip: impl FnMut(usize) + 'static,
) -> impl View {
    let n = bits.len().max(1);
    interactive_canvas_view(
        id,
        size.0.max(80.0),
        size.1.max(54.0),
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_dip_switch_bank(&mut ctx, &bits);
        },
        move |ev| {
            if let CanvasPointerEvent::Down { x, rect, .. } = ev {
                let idx = ((x / rect.width.max(1.0)) * n as f32).floor() as usize;
                on_flip(idx.min(n - 1));
            }
        },
    )
}

/// Paints a synth pitch-bend or modulation wheel with knurled horizontal ribs.
pub fn paint_mod_wheel(ctx: &mut DrawCtx<'_>, value: f32, label: &str, accent: Color) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.09, 0.11, 1.0), 8.0);
    let pad_x = 10.0;
    let w = (rect.width - pad_x * 2.0).max(16.0);
    let h = (rect.height - 28.0).max(40.0);
    ctx.rounded_rect(pad_x, 8.0, w, h, 5.0, Color::rgba(0.16, 0.17, 0.20, 1.0));

    // Knurled ribs across wheel drum.
    for i in 1..9 {
        let ry = 8.0 + h * (i as f32 / 9.0);
        ctx.hairline(pad_x + 3.0, ry, pad_x + w - 3.0, ry, Color::rgba(1.0, 1.0, 1.0, 0.10));
    }
    let ind_y = 8.0 + h * (1.0 - value.clamp(0.0, 1.0));
    ctx.rounded_rect(pad_x + 2.0, ind_y - 3.0, w - 4.0, 6.0, 2.0, accent);
    ctx.text_center(0.0, rect.height - 16.0, rect.width, 14.0, label, 9.5, Color::rgba(0.90, 0.92, 0.96, 0.95));
}

/// Interactive pitch/mod wheel: drag vertically or scroll; if `spring_return`, snaps back to `0.5` on release.
pub fn mod_wheel_view(
    id: impl Into<String>,
    value: f32,
    label: impl Into<String>,
    accent: Color,
    spring_return: bool,
    mut on_change: impl FnMut(f32) + 'static,
) -> impl View {
    let label = label.into();
    let mut cur = value.clamp(0.0, 1.0);
    interactive_canvas_view(
        id,
        56.0,
        130.0,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_mod_wheel(&mut ctx, value, &label, accent);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { y, rect, .. }
            | CanvasPointerEvent::Drag { y, rect, .. } => {
                let h = (rect.height - 28.0).max(1.0);
                cur = (1.0 - (y - 8.0) / h).clamp(0.0, 1.0);
                on_change(cur);
            }
            CanvasPointerEvent::Up { .. } if spring_return => {
                cur = 0.5;
                on_change(0.5);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                cur = (cur - dy * 0.002).clamp(0.0, 1.0);
                on_change(cur);
            }
            _ => {}
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::studio_hardware::{
        paint_analog_vu_meter, paint_channel_fader, paint_led_meter, AnalogVuSpec,
        ChannelFaderSpec, LedMeterSpec,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn studio_hardware_widgets_emit_geometry() {
        let rect = Rect::new(0.0, 0.0, 120.0, 180.0);
        let accent = Color::rgba(0.28, 0.85, 0.52, 1.0);

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(rect, &mut dl, None);
            paint_channel_fader(&mut ctx, &ChannelFaderSpec::default());
        }
        assert!(dl.commands.len() > 30);

        let mut dl2 = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 220.0, 120.0), &mut dl2, None);
            paint_analog_vu_meter(&mut ctx, &AnalogVuSpec { level: 0.72, label: "VU".into() });
        }
        assert!(dl2.commands.len() > 14);

        let mut dl3 = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 200.0, 60.0), &mut dl3, None);
            paint_seven_segment_display(&mut ctx, "12:48", accent);
        }
        assert!(dl3.commands.len() > 25);

        let mut dl4 = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 200.0, 70.0), &mut dl4, None);
            paint_flip_clock(&mut ctx, &["12", "48", "09"]);
            paint_led_meter(&mut ctx, LedMeterSpec { level: 0.7, peak_hold: 0.9, segments: 12 });
            paint_bat_toggle(&mut ctx, true, "PWR", accent);
            paint_pad_grid(&mut ctx, 2, 4, &[0.9, 0.0, 0.5, 0.2], accent);
            paint_dip_switch_bank(&mut ctx, &[true, false, true, false]);
            paint_mod_wheel(&mut ctx, 0.5, "PITCH", accent);
        }
        assert!(dl4.commands.len() > 40);
    }
}
