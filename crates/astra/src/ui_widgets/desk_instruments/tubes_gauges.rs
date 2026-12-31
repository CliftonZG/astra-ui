//! Retro Nixie vacuum-tube display, 5x7 dot-matrix LED marquee, and liquid column thermometer gauge.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;

/// Visual configuration for a warm-glowing Nixie vacuum-tube readout.
#[derive(Debug, Clone)]
pub struct NixieSpec {
    pub text: String,
    pub glow: Color,
}

impl Default for NixieSpec {
    fn default() -> Self {
        Self {
            text: "22:45:08".into(),
            glow: Color::rgba(1.0, 0.46, 0.10, 1.0),
        }
    }
}

/// Paints a row of glass Nixie vacuum tubes with warm neon cathode glow and base sockets.
pub fn paint_nixie_display(ctx: &mut DrawCtx<'_>, spec: &NixieSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.05, 0.05, 0.06, 1.0), 8.0);
    let chars: Vec<char> = spec.text.chars().collect();
    if chars.is_empty() {
        return;
    }

    let pad = 8.0;
    let gap = 5.0;
    let n = chars.len();
    let tube_w = ((rect.width - pad * 2.0 - gap * (n.saturating_sub(1) as f32)) / n as f32).max(16.0);
    let tube_h = (rect.height - pad * 2.0 - 8.0).max(28.0);

    for (i, &ch) in chars.iter().enumerate() {
        let x = pad + i as f32 * (tube_w + gap);
        let y = pad;

        // Glass dome capsule + metallic base socket.
        ctx.rounded_rect(x, y, tube_w, tube_h, tube_w * 0.42, Color::rgba(0.11, 0.10, 0.10, 1.0));
        ctx.rounded_rect(x + 2.0, y + 2.0, tube_w - 4.0, tube_h - 4.0, tube_w * 0.36, Color::rgba(0.07, 0.06, 0.06, 1.0));
        ctx.rounded_rect(x + 2.0, y + tube_h - 2.0, tube_w - 4.0, 8.0, 2.0, Color::rgba(0.24, 0.22, 0.20, 1.0));

        // Soft cathode neon halo + faint unlit wire mesh hint + bright active glyph.
        ctx.circle(
            x + tube_w * 0.5,
            y + tube_h * 0.5,
            tube_w.min(tube_h) * 0.36,
            Color::rgba(spec.glow.r, spec.glow.g, spec.glow.b, 0.14),
        );
        ctx.text_center(x, y, tube_w, tube_h, "8", (tube_h * 0.58).clamp(14.0, 32.0), Color::rgba(0.32, 0.24, 0.18, 0.12));
        ctx.text_center(x, y, tube_w, tube_h, ch.to_string(), (tube_h * 0.58).clamp(14.0, 32.0), Color::rgba(1.0, 0.62, 0.22, 1.0));
    }
}

/// Visual configuration for a 5x7 dot-matrix LED marquee display.
#[derive(Debug, Clone)]
pub struct DotMatrixSpec {
    pub text: String,
    /// Horizontal scroll column offset.
    pub scroll_col: usize,
    pub led_color: Color,
}

impl Default for DotMatrixSpec {
    fn default() -> Self {
        Self {
            text: "ASTRA DESK 24C OK".into(),
            scroll_col: 0,
            led_color: Color::rgba(1.0, 0.68, 0.14, 1.0),
        }
    }
}

/// Compact 5x7 bitmap glyph rows (5 bits per row, MSB left).
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        _ => [0x00; 7],
    }
}

/// Paints a recessed 5x7 dot-matrix LED ticker with unlit matrix cells and glowing active dots.
pub fn paint_dot_matrix_marquee(ctx: &mut DrawCtx<'_>, spec: &DotMatrixSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.05, 0.06, 0.07, 1.0), 8.0);

    let pad = 8.0;
    let rows = 7usize;
    let pitch = ((rect.height - pad * 2.0) / rows as f32).clamp(4.0, 10.0);
    let cols = (((rect.width - pad * 2.0) / pitch).floor() as usize).max(1);
    let dot_r = (pitch * 0.36).max(1.4);

    // Flatten message into column bitmasks (each char = 5 cols + 1 spacer col).
    let mut strip: Vec<u8> = Vec::new();
    for ch in spec.text.chars() {
        let g = glyph_5x7(ch);
        for c in 0..5 {
            let mut col_bits = 0u8;
            for (r, &row_bits) in g.iter().enumerate() {
                if (row_bits & (1 << (4 - c))) != 0 {
                    col_bits |= 1 << r;
                }
            }
            strip.push(col_bits);
        }
        strip.push(0);
    }
    if strip.is_empty() {
        strip.push(0);
    }

    let dim = Color::rgba(spec.led_color.r, spec.led_color.g, spec.led_color.b, 0.09);
    for c in 0..cols {
        let bits = strip[(c + spec.scroll_col) % strip.len()];
        let cx = pad + c as f32 * pitch + pitch * 0.5;
        for r in 0..rows {
            let cy = pad + r as f32 * pitch + pitch * 0.5;
            let on = (bits & (1 << r)) != 0;
            ctx.circle(cx, cy, dot_r, if on { spec.led_color } else { dim });
        }
    }
}

/// Visual configuration for a liquid column thermometer or tank level gauge.
#[derive(Debug, Clone)]
pub struct LiquidColumnSpec {
    pub label: String,
    pub unit: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub low_marker: Option<f32>,
    pub high_marker: Option<f32>,
    pub fluid_color: Color,
}

impl Default for LiquidColumnSpec {
    fn default() -> Self {
        Self {
            label: "TEMP".into(),
            unit: "°C".into(),
            value: 24.5,
            min: -10.0,
            max: 50.0,
            low_marker: Some(16.0),
            high_marker: Some(36.0),
            fluid_color: Color::rgba(0.95, 0.28, 0.24, 1.0),
        }
    }
}

/// Paints a glass liquid column thermometer / tank level gauge with meniscus, bulb, and scale ticks.
pub fn paint_liquid_column(ctx: &mut DrawCtx<'_>, spec: &LiquidColumnSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.09, 0.11, 1.0), 10.0);

    let cx = rect.width * 0.44;
    let tube_w = 18.0;
    let top_y = 24.0;
    let bulb_r = 14.0;
    let bot_y = (rect.height - bulb_r * 2.0 - 18.0).max(top_y + 40.0);
    let tube_h = bot_y - top_y;
    let span = (spec.max - spec.min).max(1e-4);
    let norm = ((spec.value - spec.min) / span).clamp(0.0, 1.0);

    ctx.text_center(0.0, 4.0, rect.width, 14.0, &spec.label, 9.5, Color::rgba(0.90, 0.93, 0.97, 0.95));

    // Glass tube housing + bottom bulb reservoir.
    ctx.rounded_rect(cx - tube_w * 0.5, top_y, tube_w, tube_h + 6.0, tube_w * 0.5, Color::rgba(0.14, 0.16, 0.20, 1.0));
    ctx.circle(cx, bot_y + bulb_r - 2.0, bulb_r, Color::rgba(0.14, 0.16, 0.20, 1.0));

    // Fluid fill + meniscus highlight + glowing bulb.
    let fill_h = (tube_h * norm).max(2.0);
    let fill_y = bot_y - fill_h;
    ctx.rounded_rect(cx - tube_w * 0.32, fill_y, tube_w * 0.64, fill_h + 6.0, 4.0, spec.fluid_color);
    ctx.hairline(cx - tube_w * 0.32, fill_y, cx + tube_w * 0.32, fill_y, Color::rgba(1.0, 1.0, 1.0, 0.65));
    ctx.circle(cx, bot_y + bulb_r - 2.0, bulb_r - 3.5, spec.fluid_color);

    // Graduated ticks + optional min/max markers.
    let tick_x = cx + tube_w * 0.5 + 4.0;
    for i in 0..=6 {
        let t = i as f32 / 6.0;
        let ty = bot_y - t * tube_h;
        ctx.hairline(tick_x, ty, tick_x + if i % 2 == 0 { 9.0 } else { 5.0 }, ty, Color::rgba(0.70, 0.74, 0.80, 0.70));
    }
    for (marker, col) in [
        (spec.low_marker, Color::rgba(0.32, 0.78, 0.96, 0.95)),
        (spec.high_marker, Color::rgba(0.98, 0.72, 0.20, 0.95)),
    ] {
        if let Some(mv) = marker {
            let mt = ((mv - spec.min) / span).clamp(0.0, 1.0);
            let my = bot_y - mt * tube_h;
            ctx.line(cx - tube_w * 0.5 - 8.0, my, cx - tube_w * 0.5 - 1.0, my, 2.2, col);
        }
    }

    let val_txt = format!("{:.1}{}", spec.value, spec.unit);
    ctx.text_center(0.0, rect.height - 16.0, rect.width, 14.0, val_txt, 10.5, Color::rgba(0.96, 0.97, 0.99, 1.0));
}

/// Interactive liquid column gauge: click/drag vertically or scroll to adjust the fluid level.
pub fn liquid_column_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: LiquidColumnSpec,
    mut on_change: impl FnMut(f32) + 'static,
) -> impl View {
    let min_v = spec.min;
    let max_v = spec.max;
    let mut cur = spec.value.clamp(min_v, max_v);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_liquid_column(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { y, rect, .. }
            | CanvasPointerEvent::Drag { y, rect, .. } => {
                let top_y = 24.0;
                let bot_y = (rect.height - 46.0).max(top_y + 40.0);
                let norm = (1.0 - (y - top_y) / (bot_y - top_y)).clamp(0.0, 1.0);
                cur = min_v + norm * (max_v - min_v);
                on_change(cur);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                let step = (max_v - min_v) * 0.02;
                cur = (cur - dy.signum() * step).clamp(min_v, max_v);
                on_change(cur);
            }
            _ => {}
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::desk_instruments::{
        paint_chronograph, paint_radial_time_range, ChronographSpec, RadialTimeRangeSpec,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn desk_instruments_emit_geometry() {
        let mut dl = DisplayList::default();
        let rect = Rect { x: 0.0, y: 0.0, width: 220.0, height: 220.0 };
        let mut ctx = DrawCtx::new(rect, &mut dl, None);
        paint_chronograph(&mut ctx, &ChronographSpec::default());
        paint_radial_time_range(&mut ctx, &RadialTimeRangeSpec::default());
        paint_nixie_display(&mut ctx, &NixieSpec::default());
        paint_dot_matrix_marquee(&mut ctx, &DotMatrixSpec::default());
        paint_liquid_column(&mut ctx, &LiquidColumnSpec::default());
        assert!(dl.commands.len() >= 50);
    }
}
