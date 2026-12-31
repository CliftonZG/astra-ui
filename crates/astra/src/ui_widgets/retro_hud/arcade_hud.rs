//! Virtual 8-way arcade fightstick + action buttons and tactical HUD bar with damage-lag trail.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;

/// Visual configuration for a virtual 8-way arcade fightstick & 4-button action cluster.
#[derive(Debug, Clone)]
pub struct ArcadeStickSpec {
    /// Normalized stick displacement `-1.0..=1.0`.
    pub stick_x: f32,
    pub stick_y: f32,
    /// Active pressed states for the 4 arcade buttons `[A, B, X, Y]`.
    pub buttons: [bool; 4],
}

impl Default for ArcadeStickSpec {
    fn default() -> Self {
        Self {
            stick_x: 0.0,
            stick_y: 0.0,
            buttons: [false, true, false, false],
        }
    }
}

/// Paints an 8-way arcade fightstick with restrictor gate, ball-top shaft, and 4 microswitch buttons.
pub fn paint_arcade_stick(ctx: &mut DrawCtx<'_>, spec: &ArcadeStickSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.09, 0.11, 1.0), 10.0);

    // Left: 8-way restrictor gate + stick shaft + crimson ball-top.
    let g_cx = rect.width * 0.28;
    let g_cy = rect.height * 0.52;
    let gate_r = (rect.height * 0.32).clamp(24.0, 44.0);
    ctx.circle(g_cx, g_cy, gate_r + 4.0, Color::rgba(0.18, 0.20, 0.24, 1.0));
    ctx.circle(g_cx, g_cy, gate_r, Color::rgba(0.05, 0.06, 0.08, 1.0));

    let sx = spec.stick_x.clamp(-1.0, 1.0);
    let sy = spec.stick_y.clamp(-1.0, 1.0);
    let mag = sx.hypot(sy).max(1.0);
    let bx = g_cx + (sx / mag) * (gate_r * 0.68);
    let by = g_cy + (sy / mag) * (gate_r * 0.68);
    ctx.line(g_cx, g_cy, bx, by, 7.0, Color::rgba(0.76, 0.80, 0.86, 1.0));
    ctx.circle(bx, by, 14.0, Color::rgba(0.90, 0.18, 0.22, 1.0));
    ctx.circle(bx - 4.0, by - 4.0, 4.0, Color::rgba(1.0, 0.72, 0.72, 0.45));

    // Right: 2x2 Sanwa-style arcade buttons.
    let labels = ["A", "B", "X", "Y"];
    let colors = [
        Color::rgba(0.24, 0.86, 0.48, 1.0),
        Color::rgba(0.96, 0.28, 0.28, 1.0),
        Color::rgba(0.28, 0.64, 0.98, 1.0),
        Color::rgba(0.98, 0.76, 0.20, 1.0),
    ];
    let base_x = rect.width * 0.64;
    let base_y = rect.height * 0.36;
    for i in 0..4 {
        let col = i % 2;
        let row = i / 2;
        let cx = base_x + col as f32 * 52.0;
        let cy = base_y + row as f32 * 48.0 + if col == 1 { -8.0 } else { 0.0 };
        let pressed = spec.buttons[i];
        let c = colors[i];
        ctx.circle(cx, cy, 19.0, Color::rgba(0.18, 0.20, 0.24, 1.0));
        ctx.circle(cx, cy, if pressed { 14.5 } else { 16.0 }, if pressed { c } else { Color::rgba(c.r * 0.55, c.g * 0.55, c.b * 0.55, 0.92) });
        ctx.text_center(cx - 14.0, cy - 8.0, 28.0, 16.0, labels[i], 11.5, Color::rgba(1.0, 1.0, 1.0, 1.0));
    }
}

/// Interactive arcade fightstick: drag left side to move stick (spring-returns on release), click right side buttons to toggle.
pub fn arcade_stick_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: ArcadeStickSpec,
    mut on_input: impl FnMut(f32, f32, [bool; 4]) + 'static,
) -> impl View {
    let mut sx = spec.stick_x;
    let mut sy = spec.stick_y;
    let mut btns = spec.buttons;
    let mut dragging_stick = false;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_arcade_stick(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, y, rect, .. } => {
                if x < rect.width * 0.52 {
                    dragging_stick = true;
                    let g_cx = rect.width * 0.28;
                    let g_cy = rect.height * 0.52;
                    let gate_r = (rect.height * 0.32).clamp(24.0, 44.0);
                    sx = ((x - g_cx) / gate_r).clamp(-1.0, 1.0);
                    sy = ((y - g_cy) / gate_r).clamp(-1.0, 1.0);
                } else {
                    let col = usize::from(x >= rect.width * 0.64 + 26.0);
                    let row = usize::from(y >= rect.height * 0.52);
                    let idx = (row * 2 + col).min(3);
                    btns[idx] = !btns[idx];
                }
                on_input(sx, sy, btns);
            }
            CanvasPointerEvent::Drag { x, y, rect, .. } if dragging_stick => {
                let g_cx = rect.width * 0.28;
                let g_cy = rect.height * 0.52;
                let gate_r = (rect.height * 0.32).clamp(24.0, 44.0);
                sx = ((x - g_cx) / gate_r).clamp(-1.0, 1.0);
                sy = ((y - g_cy) / gate_r).clamp(-1.0, 1.0);
                on_input(sx, sy, btns);
            }
            CanvasPointerEvent::Up { .. } if dragging_stick => {
                dragging_stick = false;
                sx = 0.0;
                sy = 0.0;
                on_input(sx, sy, btns);
            }
            _ => {}
        },
    )
}

/// Visual configuration for a tactical gaming HUD bar with delayed damage-lag ghost fill.
#[derive(Debug, Clone)]
pub struct TacticalHudSpec {
    pub label: String,
    /// Current fill `0.0..=1.0`.
    pub value: f32,
    /// Delayed damage/peak trail `0.0..=1.0` (rendered in warning color behind `value`).
    pub lag_value: f32,
    pub fill_color: Color,
    pub lag_color: Color,
}

impl Default for TacticalHudSpec {
    fn default() -> Self {
        Self {
            label: "SHIELD INTEGRITY".into(),
            value: 0.62,
            lag_value: 0.84,
            fill_color: Color::rgba(0.22, 0.86, 0.96, 1.0),
            lag_color: Color::rgba(0.98, 0.34, 0.24, 0.85),
        }
    }
}

/// Paints a corner-bracket tactical HUD bar with segmented cells and delayed damage-lag ghost fill.
pub fn paint_tactical_hud_bar(ctx: &mut DrawCtx<'_>, spec: &TacticalHudSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.05, 0.07, 0.09, 1.0), 4.0);

    // Tactical corner brackets.
    let brk = Color::rgba(spec.fill_color.r, spec.fill_color.g, spec.fill_color.b, 0.72);
    let len = 10.0;
    ctx.line(2.0, 2.0, 2.0 + len, 2.0, 2.0, brk);
    ctx.line(2.0, 2.0, 2.0, 2.0 + len, 2.0, brk);
    ctx.line(rect.width - 2.0 - len, 2.0, rect.width - 2.0, 2.0, 2.0, brk);
    ctx.line(rect.width - 2.0, 2.0, rect.width - 2.0, 2.0 + len, 2.0, brk);
    ctx.line(2.0, rect.height - 2.0, 2.0 + len, rect.height - 2.0, 2.0, brk);
    ctx.line(2.0, rect.height - 2.0 - len, 2.0, rect.height - 2.0, 2.0, brk);
    ctx.line(rect.width - 2.0 - len, rect.height - 2.0, rect.width - 2.0, rect.height - 2.0, 2.0, brk);
    ctx.line(rect.width - 2.0, rect.height - 2.0 - len, rect.width - 2.0, rect.height - 2.0, 2.0, brk);

    let pad = 12.0;
    let w = (rect.width - pad * 2.0).max(40.0);
    let val = spec.value.clamp(0.0, 1.0);
    let lag = spec.lag_value.clamp(val, 1.0);

    ctx.text(pad, 6.0, w * 0.65, 14.0, &spec.label, 9.5, Color::rgba(0.90, 0.94, 0.98, 0.96));
    ctx.text_right(pad + w * 0.65, 6.0, w * 0.35, 14.0, format!("{:.0}%", val * 100.0), 10.5, spec.fill_color);

    // Segmented bar cells with damage-lag ghost fill.
    let segs = 16usize;
    let gap = 3.0;
    let seg_w = ((w - gap * (segs - 1) as f32) / segs as f32).max(3.0);
    let bar_y = 24.0;
    let bar_h = (rect.height - bar_y - 10.0).max(12.0);
    for i in 0..segs {
        let t = (i as f32 + 0.5) / segs as f32;
        let sx = pad + i as f32 * (seg_w + gap);
        let col = if t <= val {
            spec.fill_color
        } else if t <= lag {
            spec.lag_color
        } else {
            Color::rgba(0.16, 0.19, 0.23, 0.9)
        };
        ctx.rounded_rect(sx, bar_y, seg_w, bar_h, 2.0, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::retro_hud::{
        paint_cassette_transport, paint_oscilloscope, CassetteTransportSpec, OscilloscopeSpec,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn retro_hud_emit_geometry() {
        let mut dl = DisplayList::default();
        let rect = Rect { x: 0.0, y: 0.0, width: 260.0, height: 150.0 };
        let mut ctx = DrawCtx::new(rect, &mut dl, None);
        paint_cassette_transport(&mut ctx, &CassetteTransportSpec::default());
        paint_oscilloscope(&mut ctx, &OscilloscopeSpec::default());
        paint_arcade_stick(&mut ctx, &ArcadeStickSpec::default());
        paint_tactical_hud_bar(&mut ctx, &TacticalHudSpec::default());
        assert!(dl.commands.len() >= 50);
    }
}
