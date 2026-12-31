//! Knurled jog/thumbwheel, discrete notched rotary selector switch, and combination tumbler drum.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Visual configuration for a knurled mechanical jog / thumbwheel.
#[derive(Debug, Clone)]
pub struct JogWheelSpec {
    pub label: String,
    /// Continuous scroll / scrub value (arbitrary units; ridges shift smoothly with fractional phase).
    pub value: f32,
    pub accent: Color,
}

impl Default for JogWheelSpec {
    fn default() -> Self {
        Self {
            label: "JOG".into(),
            value: 0.0,
            accent: Color::rgba(0.24, 0.78, 0.96, 1.0),
        }
    }
}

/// Paints a recessed horizontal knurled metal thumbwheel with phase-shifted ridges and center detent.
pub fn paint_jog_wheel(ctx: &mut DrawCtx<'_>, spec: &JogWheelSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.09, 0.11, 1.0), 8.0);

    let pad_x = 10.0;
    let well_y = 22.0;
    let well_w = (rect.width - pad_x * 2.0).max(40.0);
    let well_h = (rect.height - 44.0).max(24.0);

    ctx.text(pad_x, 4.0, well_w * 0.5, 14.0, &spec.label, 10.0, Color::rgba(0.84, 0.87, 0.92, 0.92));
    let val_txt = format!("{:+.1}", spec.value);
    ctx.text(pad_x + well_w * 0.5, 4.0, well_w * 0.5, 14.0, &val_txt, 10.0, spec.accent);

    // Recessed housing well + brushed metallic drum body.
    ctx.rounded_rect(pad_x, well_y, well_w, well_h, 6.0, Color::rgba(0.04, 0.04, 0.05, 1.0));
    ctx.rounded_rect(pad_x + 3.0, well_y + 3.0, well_w - 6.0, well_h - 6.0, 4.0, Color::rgba(0.20, 0.22, 0.26, 1.0));

    // Knurled ribs shifting smoothly with value phase; shaded darker near left/right drum edges.
    let step = 11.0;
    let phase = (spec.value * 18.0).rem_euclid(step);
    let mut rx = pad_x + 6.0 + phase;
    let max_x = pad_x + well_w - 6.0;
    while rx < max_x {
        let u = ((rx - pad_x) / well_w).clamp(0.0, 1.0);
        let curve = (u * PI).sin().max(0.15);
        let hi = Color::rgba(1.0, 1.0, 1.0, 0.28 * curve);
        let lo = Color::rgba(0.0, 0.0, 0.0, 0.45 * curve);
        ctx.line(rx, well_y + 5.0, rx, well_y + well_h - 5.0, 1.6, hi);
        ctx.line(rx + 2.0, well_y + 5.0, rx + 2.0, well_y + well_h - 5.0, 1.4, lo);
        rx += step;
    }

    // Center detent pointer tick.
    let cx = pad_x + well_w * 0.5;
    ctx.rounded_rect(cx - 2.0, well_y + 1.0, 4.0, 7.0, 1.5, spec.accent);
    ctx.text(0.0, rect.height - 16.0, rect.width, 14.0, "DRAG OR SCROLL", 8.5, Color::rgba(0.60, 0.64, 0.70, 0.85));
}

/// Interactive horizontal knurled jog/thumbwheel (drag horizontally or scroll mouse wheel).
pub fn jog_wheel_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: JogWheelSpec,
    mut on_change: impl FnMut(f32) + 'static,
) -> impl View {
    let mut cur = spec.value;
    let mut last_x: Option<f32> = None;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_jog_wheel(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, .. } => last_x = Some(x),
            CanvasPointerEvent::Drag { x, .. } => {
                if let Some(prev) = last_x {
                    cur += (x - prev) * 0.06;
                    on_change(cur);
                }
                last_x = Some(x);
            }
            CanvasPointerEvent::Up { .. } => last_x = None,
            CanvasPointerEvent::Wheel { dy, .. } => {
                cur -= dy * 0.02;
                on_change(cur);
            }
            _ => {}
        },
    )
}

/// Visual configuration for a discrete notched rotary selector switch.
#[derive(Debug, Clone)]
pub struct RotarySelectorSpec {
    pub label: String,
    pub positions: Vec<String>,
    pub selected: usize,
    pub accent: Color,
}

impl Default for RotarySelectorSpec {
    fn default() -> Self {
        Self {
            label: "INPUT".into(),
            positions: vec!["OFF".into(), "AUX".into(), "PHONO".into(), "TAPE".into(), "LINE".into()],
            selected: 1,
            accent: Color::rgba(0.96, 0.66, 0.22, 1.0),
        }
    }
}

/// Paints a discrete multi-position notched rotary selector dial with stop dots and pointer bar.
pub fn paint_rotary_selector(ctx: &mut DrawCtx<'_>, spec: &RotarySelectorSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.09, 0.11, 1.0), 10.0);

    let count = spec.positions.len().max(2);
    let sel = spec.selected.min(count - 1);
    let cx = rect.width * 0.5;
    let cy = rect.height * 0.52;
    let r = (rect.width.min(rect.height) * 0.30).max(20.0);

    ctx.text(0.0, 4.0, rect.width, 14.0, &spec.label, 10.0, Color::rgba(0.84, 0.87, 0.92, 0.9));

    // Outer bezel + stop dots spanning -135 deg to +135 deg (top = -90 deg).
    let start_ang = -PI * 1.25;
    let sweep = PI * 1.50;
    for i in 0..count {
        let t = i as f32 / (count - 1) as f32;
        let ang = start_ang + t * sweep;
        let dot_r = r + 11.0;
        let dx = cx + ang.cos() * dot_r;
        let dy = cy + ang.sin() * dot_r;
        let is_sel = i == sel;
        let dot_col = if is_sel { spec.accent } else { Color::rgba(0.55, 0.58, 0.64, 0.65) };
        ctx.circle(dx, dy, if is_sel { 3.5 } else { 2.2 }, dot_col);
    }

    // Knurled heavy selector cap.
    ctx.circle(cx, cy, r + 2.0, Color::rgba(0.04, 0.05, 0.06, 1.0));
    ctx.circle(cx, cy, r, Color::rgba(0.20, 0.22, 0.26, 1.0));
    ctx.circle(cx, cy, r * 0.78, Color::rgba(0.15, 0.16, 0.19, 1.0));

    // Pointer bar pointing cleanly to active notch.
    let sel_t = sel as f32 / (count - 1) as f32;
    let sel_ang = start_ang + sel_t * sweep;
    let px0 = cx - sel_ang.cos() * (r * 0.28);
    let py0 = cy - sel_ang.sin() * (r * 0.28);
    let px1 = cx + sel_ang.cos() * (r * 0.86);
    let py1 = cy + sel_ang.sin() * (r * 0.86);
    ctx.line(px0, py0, px1, py1, 5.0, Color::rgba(0.86, 0.88, 0.92, 0.92));
    ctx.line(cx + sel_ang.cos() * (r * 0.35), cy + sel_ang.sin() * (r * 0.35), px1, py1, 2.4, spec.accent);

    let active_lbl = spec.positions.get(sel).map(String::as_str).unwrap_or("");
    ctx.text(0.0, rect.height - 17.0, rect.width, 15.0, active_lbl, 10.5, spec.accent);
}

/// Interactive notched rotary selector: click or scroll to snap between discrete positions.
pub fn rotary_selector_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: RotarySelectorSpec,
    mut on_select: impl FnMut(usize) + 'static,
) -> impl View {
    let count = spec.positions.len().max(2);
    let mut cur = spec.selected.min(count - 1);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_rotary_selector(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { .. } => {
                cur = (cur + 1) % count;
                on_select(cur);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                cur = if dy < 0.0 {
                    (cur + 1).min(count - 1)
                } else {
                    cur.saturating_sub(1)
                };
                on_select(cur);
            }
            _ => {}
        },
    )
}

/// Visual configuration for a mechanical multi-digit combination tumbler drum picker.
#[derive(Debug, Clone)]
pub struct TumblerLockSpec {
    pub label: String,
    pub digits: Vec<u8>,
    pub accent: Color,
}

impl Default for TumblerLockSpec {
    fn default() -> Self {
        Self {
            label: "VAULT CODE".into(),
            digits: vec![4, 2, 0, 7],
            accent: Color::rgba(0.95, 0.72, 0.25, 1.0),
        }
    }
}

/// Paints a recessed mechanical combination tumbler showing `d-1`, `d`, `d+1` per metallic drum.
pub fn paint_tumbler_lock(ctx: &mut DrawCtx<'_>, spec: &TumblerLockSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.09, 0.11, 1.0), 8.0);
    if spec.digits.is_empty() {
        return;
    }

    let pad = 10.0;
    let gap = 7.0;
    let n = spec.digits.len();
    let drum_w = ((rect.width - pad * 2.0 - gap * (n.saturating_sub(1) as f32)) / n as f32).max(24.0);
    let drum_y = 22.0;
    let drum_h = (rect.height - 38.0).max(48.0);

    ctx.text(pad, 4.0, rect.width - pad * 2.0, 14.0, &spec.label, 10.0, Color::rgba(0.84, 0.87, 0.92, 0.9));

    for (i, &digit) in spec.digits.iter().enumerate() {
        let d = digit % 10;
        let prev = (d + 9) % 10;
        let next = (d + 1) % 10;
        let x = pad + i as f32 * (drum_w + gap);

        // Recessed metallic drum cylinder with top/bottom curvature shading.
        ctx.rounded_rect(x, drum_y, drum_w, drum_h, 5.0, Color::rgba(0.17, 0.18, 0.21, 1.0));
        ctx.rounded_rect(x, drum_y, drum_w, drum_h * 0.28, 4.0, Color::rgba(0.05, 0.05, 0.07, 0.55));
        ctx.rounded_rect(x, drum_y + drum_h * 0.72, drum_w, drum_h * 0.28, 4.0, Color::rgba(0.05, 0.05, 0.07, 0.55));

        // Center read window highlight.
        let win_h = drum_h * 0.34;
        let win_y = drum_y + (drum_h - win_h) * 0.5;
        ctx.hairline(x + 2.0, win_y, x + drum_w - 2.0, win_y, Color::rgba(spec.accent.r, spec.accent.g, spec.accent.b, 0.45));
        ctx.hairline(x + 2.0, win_y + win_h, x + drum_w - 2.0, win_y + win_h, Color::rgba(spec.accent.r, spec.accent.g, spec.accent.b, 0.45));

        ctx.text(x, drum_y + 2.0, drum_w, drum_h * 0.28, prev.to_string(), 11.0, Color::rgba(0.60, 0.63, 0.68, 0.55));
        ctx.text(x, win_y, drum_w, win_h, d.to_string(), 19.0, Color::rgba(0.97, 0.96, 0.92, 1.0));
        ctx.text(x, drum_y + drum_h * 0.70, drum_w, drum_h * 0.28, next.to_string(), 11.0, Color::rgba(0.60, 0.63, 0.68, 0.55));
    }

    ctx.text(0.0, rect.height - 14.0, rect.width, 12.0, "CLICK TOP/BOT OF DRUM", 8.5, Color::rgba(0.60, 0.64, 0.70, 0.85));
}

/// Interactive combination tumbler: click top half of a drum to decrement, bottom half to increment.
pub fn tumbler_lock_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: TumblerLockSpec,
    mut on_step: impl FnMut(usize, i8) + 'static,
) -> impl View {
    let n = spec.digits.len().max(1);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_tumbler_lock(&mut ctx, &paint_spec);
        },
        move |ev| {
            if let CanvasPointerEvent::Down { x, y, rect, .. } = ev {
                let pad = 10.0;
                let inner_w = (rect.width - pad * 2.0).max(1.0);
                let idx = (((x - pad) / inner_w) * n as f32).floor().clamp(0.0, (n - 1) as f32) as usize;
                let delta = if y < rect.height * 0.5 { -1 } else { 1 };
                on_step(idx, delta);
            }
        },
    )
}
