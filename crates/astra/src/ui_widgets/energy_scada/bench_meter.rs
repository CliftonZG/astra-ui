//! Bench digital multimeter and interactive 8-bit binary register with Hex/Dec/ASCII decode.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Visual configuration for a Fluke-style bench digital multimeter.
#[derive(Debug, Clone)]
pub struct MultimeterSpec {
    /// Active rotary range index (`0=V~, 1=V=, 2=Ω, 3=A, 4=Hz`).
    pub mode_idx: usize,
    pub reading: String,
    /// Normalized bargraph level `0.0..=1.0`.
    pub bar_frac: f32,
}

impl Default for MultimeterSpec {
    fn default() -> Self {
        Self {
            mode_idx: 1,
            reading: "12.48 V".into(),
            bar_frac: 0.62,
        }
    }
}

const DMM_MODES: [&str; 5] = ["V~", "V=", "Ω", "A", "Hz"];

/// Paints a yellow-holster bench digital multimeter with backlit LCD, range dial, and banana jacks.
pub fn paint_multimeter(ctx: &mut DrawCtx<'_>, spec: &MultimeterSpec) {
    let rect = ctx.rect;
    // Rugged yellow rubberized holster + dark inner faceplate.
    ctx.clear(Color::rgba(0.92, 0.72, 0.14, 1.0), 12.0);
    ctx.rounded_rect(7.0, 7.0, rect.width - 14.0, rect.height - 14.0, 8.0, Color::rgba(0.11, 0.12, 0.14, 1.0));

    // Backlit olive-green LCD readout + analog bargraph.
    let lcd_x = 16.0;
    let lcd_w = (rect.width - 32.0).max(60.0);
    ctx.rounded_rect(lcd_x, 16.0, lcd_w, 50.0, 5.0, Color::rgba(0.68, 0.76, 0.62, 1.0));
    ctx.text_right(lcd_x + 6.0, 20.0, lcd_w - 14.0, 26.0, &spec.reading, 20.0, Color::rgba(0.08, 0.11, 0.08, 1.0));
    let segs = 16usize;
    let sw = (lcd_w - 16.0) / segs as f32;
    let lit = ((spec.bar_frac.clamp(0.0, 1.0)) * segs as f32).round() as usize;
    for i in 0..segs {
        let col = if i < lit { Color::rgba(0.10, 0.14, 0.10, 0.92) } else { Color::rgba(0.10, 0.14, 0.10, 0.14) };
        ctx.rounded_rect(lcd_x + 8.0 + i as f32 * sw, 52.0, (sw - 2.0).max(2.0), 7.0, 1.0, col);
    }

    // Center rotary range selector dial.
    let cx = rect.width * 0.5;
    let cy = rect.height * 0.56;
    let r = (rect.width.min(rect.height) * 0.17).clamp(22.0, 32.0);
    let idx = spec.mode_idx.min(DMM_MODES.len() - 1);
    let start_ang = -PI * 1.15;
    let sweep = PI * 1.30;
    for (i, &lbl) in DMM_MODES.iter().enumerate() {
        let ang = start_ang + (i as f32 / (DMM_MODES.len() - 1) as f32) * sweep;
        let lx = cx + ang.cos() * (r + 14.0);
        let ly = cy + ang.sin() * (r + 14.0);
        let col = if i == idx { Color::rgba(0.98, 0.78, 0.22, 1.0) } else { Color::rgba(0.76, 0.80, 0.86, 0.85) };
        ctx.text_center(lx - 14.0, ly - 6.0, 28.0, 12.0, lbl, 9.0, col);
    }
    ctx.circle(cx, cy, r, Color::rgba(0.22, 0.24, 0.28, 1.0));
    let sel_ang = start_ang + (idx as f32 / (DMM_MODES.len() - 1) as f32) * sweep;
    ctx.line(cx - sel_ang.cos() * (r * 0.4), cy - sel_ang.sin() * (r * 0.4), cx + sel_ang.cos() * (r * 0.85), cy + sel_ang.sin() * (r * 0.85), 5.0, Color::rgba(0.94, 0.96, 0.98, 1.0));

    // Bottom 3 banana plug sockets (10A, COM, VΩmA).
    let jy = rect.height - 26.0;
    let jacks = [("10A", Color::rgba(0.90, 0.22, 0.24, 1.0)), ("COM", Color::rgba(0.32, 0.34, 0.38, 1.0)), ("VΩ", Color::rgba(0.90, 0.22, 0.24, 1.0))];
    for (i, &(lbl, col)) in jacks.iter().enumerate() {
        let jx = rect.width * (0.24 + i as f32 * 0.26);
        ctx.circle(jx, jy, 9.0, col);
        ctx.circle(jx, jy, 4.5, Color::rgba(0.04, 0.05, 0.06, 1.0));
        ctx.text_center(jx - 18.0, jy - 21.0, 36.0, 11.0, lbl, 8.0, Color::rgba(0.84, 0.87, 0.92, 0.9));
    }
}

/// Interactive multimeter: click or scroll to step through measurement ranges (`V~ / V= / Ω / A / Hz`).
pub fn multimeter_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: MultimeterSpec,
    mut on_mode: impl FnMut(usize) + 'static,
) -> impl View {
    let mut idx = spec.mode_idx.min(DMM_MODES.len() - 1);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_multimeter(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { .. } => {
                idx = (idx + 1) % DMM_MODES.len();
                on_mode(idx);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                idx = if dy < 0.0 { (idx + 1).min(DMM_MODES.len() - 1) } else { idx.saturating_sub(1) };
                on_mode(idx);
            }
            _ => {}
        },
    )
}

/// Visual configuration for an interactive 8-bit binary register & Hex/Dec/ASCII decoder.
#[derive(Debug, Clone)]
pub struct BinaryRegisterSpec {
    pub value: u8,
    pub label: String,
}

impl Default for BinaryRegisterSpec {
    fn default() -> Self {
        Self {
            value: 0x41, // 'A'
            label: "8-BIT REGISTER".into(),
        }
    }
}

/// Paints an 8-bit LED & toggle register with live Hex, Decimal, and ASCII decoding.
pub fn paint_binary_register(ctx: &mut DrawCtx<'_>, spec: &BinaryRegisterSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 10.0);

    let pad = 12.0;
    let w = (rect.width - pad * 2.0).max(160.0);
    let ascii = if (0x20..=0x7E).contains(&spec.value) {
        format!("'{}'", spec.value as char)
    } else {
        "·".into()
    };
    ctx.text(pad, 6.0, w * 0.5, 14.0, &spec.label, 9.5, Color::rgba(0.84, 0.88, 0.94, 0.92));
    ctx.text_right(
        pad + w * 0.35,
        6.0,
        w * 0.65,
        14.0,
        format!("0x{:02X}  |  {}  |  {}", spec.value, spec.value, ascii),
        10.0,
        Color::rgba(0.28, 0.92, 0.64, 1.0),
    );

    let cw = w / 8.0;
    for bit in 0..8usize {
        let shift = 7 - bit;
        let on = ((spec.value >> shift) & 1) != 0;
        let cx = pad + (bit as f32 + 0.5) * cw;
        let led_col = if on { Color::rgba(0.24, 0.94, 0.56, 1.0) } else { Color::rgba(0.20, 0.24, 0.28, 1.0) };
        ctx.circle(cx, 38.0, 7.0, led_col);
        ctx.rounded_rect(cx - 12.0, 52.0, 24.0, 26.0, 4.0, if on { Color::rgba(0.20, 0.42, 0.30, 1.0) } else { Color::rgba(0.15, 0.17, 0.21, 1.0) });
        ctx.text_center(cx - 12.0, 57.0, 24.0, 16.0, if on { "1" } else { "0" }, 11.5, Color::rgba(0.96, 0.97, 0.99, 1.0));
        ctx.text_center(cx - 14.0, 82.0, 28.0, 12.0, format!("b{shift}"), 8.0, Color::rgba(0.68, 0.72, 0.78, 0.85));
    }
}

/// Interactive 8-bit binary register: click any bit column to flip that bit.
pub fn binary_register_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: BinaryRegisterSpec,
    mut on_change: impl FnMut(u8) + 'static,
) -> impl View {
    let mut val = spec.value;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_binary_register(&mut ctx, &paint_spec);
        },
        move |ev| {
            if let CanvasPointerEvent::Down { x, rect, .. } = ev {
                let pad = 12.0;
                let w = (rect.width - pad * 2.0).max(1.0);
                let col = (((x - pad) / w) * 8.0).floor().clamp(0.0, 7.0) as usize;
                val ^= 1 << (7 - col);
                on_change(val);
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::energy_scada::{
        paint_energy_flow, paint_pid_mimic, EnergyFlowSpec, PidMimicSpec,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn energy_scada_emit_geometry() {
        let mut dl = DisplayList::default();
        let rect = Rect { x: 0.0, y: 0.0, width: 320.0, height: 220.0 };
        let mut ctx = DrawCtx::new(rect, &mut dl, None);
        paint_energy_flow(&mut ctx, &EnergyFlowSpec::default());
        paint_pid_mimic(&mut ctx, &PidMimicSpec::default());
        paint_multimeter(&mut ctx, &MultimeterSpec::default());
        paint_binary_register(&mut ctx, &BinaryRegisterSpec::default());
        assert!(dl.commands.len() >= 80);
    }
}
