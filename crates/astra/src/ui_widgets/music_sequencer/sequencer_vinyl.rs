//! TR-808/909 16-step drum sequencer and spinning vinyl turntable with pivoting tonearm.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Visual configuration for a TR-808 / 909 style 4-track × 16-step drum sequencer.
#[derive(Debug, Clone)]
pub struct StepSequencerSpec {
    pub track_names: [&'static str; 4],
    pub steps: [[bool; 16]; 4],
    pub playhead: usize,
}

impl Default for StepSequencerSpec {
    fn default() -> Self {
        Self {
            track_names: ["BD", "SD", "CH", "CP"],
            steps: [
                [true, false, false, false, true, false, false, false, true, false, false, false, true, false, true, false],
                [false, false, false, false, true, false, false, false, false, false, false, false, true, false, false, false],
                [true, false, true, false, true, false, true, true, true, false, true, false, true, false, true, false],
                [false, false, false, false, true, false, false, false, false, false, false, false, true, false, false, true],
            ],
            playhead: 4,
        }
    }
}

/// Paints a classic TR-808 4-color grouped 16-step drum sequencer with chasing playhead LEDs.
pub fn paint_step_sequencer(ctx: &mut DrawCtx<'_>, spec: &StepSequencerSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.08, 0.10, 1.0), 10.0);

    let left_pad = 38.0;
    let right_pad = 10.0;
    let top_pad = 24.0;
    let grid_w = (rect.width - left_pad - right_pad).max(160.0);
    let grid_h = (rect.height - top_pad - 12.0).max(80.0);
    let cw = grid_w / 16.0;
    let rh = grid_h / 4.0;

    ctx.text(10.0, 5.0, rect.width - 20.0, 13.0, "TR-808 16-STEP SEQUENCER  (CLICK PADS)", 9.0, Color::rgba(0.96, 0.62, 0.20, 0.95));

    let group_cols = [
        Color::rgba(0.92, 0.24, 0.22, 1.0),
        Color::rgba(0.96, 0.56, 0.18, 1.0),
        Color::rgba(0.96, 0.84, 0.22, 1.0),
        Color::rgba(0.90, 0.90, 0.86, 1.0),
    ];

    for (r, track) in spec.steps.iter().enumerate() {
        let ry = top_pad + r as f32 * rh;
        ctx.text_center(4.0, ry + rh * 0.25, left_pad - 8.0, 14.0, spec.track_names[r], 9.5, Color::rgba(0.86, 0.89, 0.94, 0.92));
        for (c, &on) in track.iter().enumerate() {
            let x = left_pad + c as f32 * cw + 1.5;
            let y = ry + 2.5;
            let w = (cw - 3.0).max(6.0);
            let h = (rh - 5.0).max(10.0);
            let gcol = group_cols[c / 4];
            let is_play = c == (spec.playhead % 16);
            let bg = if on {
                gcol
            } else if is_play {
                Color::rgba(0.28, 0.30, 0.36, 1.0)
            } else {
                Color::rgba(0.16, 0.17, 0.20, 1.0)
            };
            ctx.rounded_rect(x, y, w, h, 3.0, bg);
            // Tiny top LED pip on each step key.
            let led = if is_play {
                Color::rgba(0.24, 0.96, 0.58, 1.0)
            } else if on {
                Color::rgba(1.0, 1.0, 1.0, 0.85)
            } else {
                Color::rgba(0.06, 0.06, 0.08, 0.6)
            };
            ctx.circle(x + w * 0.5, y + 5.0, 2.0, led);
        }
    }
}

/// Interactive 16-step sequencer: click any pad to toggle its trigger.
pub fn step_sequencer_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: StepSequencerSpec,
    mut on_toggle: impl FnMut(usize, usize) + 'static,
) -> impl View {
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_step_sequencer(&mut ctx, &paint_spec);
        },
        move |ev| {
            if let CanvasPointerEvent::Down { x, y, rect, .. } = ev {
                let left_pad = 38.0;
                let top_pad = 24.0;
                let gw = (rect.width - left_pad - 10.0).max(1.0);
                let gh = (rect.height - top_pad - 12.0).max(1.0);
                if x >= left_pad && y >= top_pad && x <= left_pad + gw && y <= top_pad + gh {
                    let c = (((x - left_pad) / gw) * 16.0).floor().clamp(0.0, 15.0) as usize;
                    let r = (((y - top_pad) / gh) * 4.0).floor().clamp(0.0, 3.0) as usize;
                    on_toggle(r, c);
                }
            }
        },
    )
}

/// Visual configuration for a spinning vinyl turntable platter & pivoting S-curve tonearm.
#[derive(Debug, Clone)]
pub struct VinylTurntableSpec {
    /// Track progress `0.0..=1.0` controlling tonearm angle & platter rotation.
    pub progress: f32,
    pub label: String,
    pub label_color: Color,
}

impl Default for VinylTurntableSpec {
    fn default() -> Self {
        Self {
            progress: 0.35,
            label: "33 RPM".into(),
            label_color: Color::rgba(0.92, 0.30, 0.24, 1.0),
        }
    }
}

/// Paints a direct-drive vinyl turntable with strobe dots, grooves, center label, and tonearm.
pub fn paint_vinyl_turntable(ctx: &mut DrawCtx<'_>, spec: &VinylTurntableSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.09, 0.10, 0.12, 1.0), 10.0);

    let p = spec.progress.clamp(0.0, 1.0);
    let cx = rect.width * 0.42;
    let cy = rect.height * 0.52;
    let r = (rect.height * 0.40).min(rect.width * 0.36).max(38.0);

    // Metallic strobe platter rim + vinyl disc + concentric grooves.
    ctx.circle(cx, cy, r + 5.0, Color::rgba(0.32, 0.34, 0.38, 1.0));
    ctx.circle(cx, cy, r, Color::rgba(0.05, 0.05, 0.06, 1.0));
    for i in 0..24 {
        let a = (i as f32 / 24.0) * PI * 2.0 + p * PI * 8.0;
        ctx.circle(cx + a.cos() * (r + 2.5), cy + a.sin() * (r + 2.5), 1.3, Color::rgba(0.86, 0.88, 0.92, 0.72));
    }
    for gr in [0.84_f32, 0.68, 0.52] {
        let mut pts = Vec::with_capacity(49);
        for s in 0..=48 {
            let a = (s as f32 / 48.0) * PI * 2.0;
            pts.push((cx + a.cos() * (r * gr), cy + a.sin() * (r * gr)));
        }
        ctx.polyline(&pts, 1.0, Color::rgba(1.0, 1.0, 1.0, 0.07));
    }

    // Center record label + spindle.
    ctx.circle(cx, cy, r * 0.34, spec.label_color);
    ctx.circle(cx, cy, 4.0, Color::rgba(0.88, 0.90, 0.94, 1.0));
    ctx.text_center(cx - 24.0, cy + 8.0, 48.0, 12.0, &spec.label, 8.0, Color::rgba(0.98, 0.98, 1.0, 0.95));

    // Pivoting metallic tonearm on the right side tracking the grooves.
    let pivot = (rect.width * 0.84, rect.height * 0.24);
    ctx.circle(pivot.0, pivot.1, 12.0, Color::rgba(0.36, 0.39, 0.44, 1.0));
    ctx.circle(pivot.0, pivot.1, 5.0, Color::rgba(0.14, 0.16, 0.18, 1.0));
    let arm_ang = PI * 0.64 + p * 0.36;
    let arm_len = r * 1.15;
    let tip = (pivot.0 + arm_ang.cos() * arm_len, pivot.1 + arm_ang.sin() * arm_len);
    ctx.line(pivot.0, pivot.1, tip.0, tip.1, 3.6, Color::rgba(0.82, 0.85, 0.90, 1.0));
    ctx.rounded_rect(tip.0 - 5.0, tip.1 - 3.0, 10.0, 6.0, 2.0, Color::rgba(0.96, 0.72, 0.20, 1.0));
}

/// Interactive vinyl turntable: drag horizontally or scroll to scrub tonearm across grooves.
pub fn vinyl_turntable_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: VinylTurntableSpec,
    mut on_progress: impl FnMut(f32) + 'static,
) -> impl View {
    let mut cur = spec.progress.clamp(0.0, 1.0);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_vinyl_turntable(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, rect, .. }
            | CanvasPointerEvent::Drag { x, rect, .. } => {
                cur = (x / rect.width.max(1.0)).clamp(0.0, 1.0);
                on_progress(cur);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                cur = (cur - dy.signum() * 0.05).clamp(0.0, 1.0);
                on_progress(cur);
            }
            _ => {}
        },
    )
}
