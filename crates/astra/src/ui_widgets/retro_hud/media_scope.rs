//! Retro cassette tape transport and CRT oscilloscope / XY Lissajous phosphor scope.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Visual configuration for a retro cassette tape deck transport.
#[derive(Debug, Clone)]
pub struct CassetteTransportSpec {
    pub title: String,
    /// Normalized tape playback position `0.0..=1.0`.
    pub progress: f32,
    pub accent: Color,
}

impl Default for CassetteTransportSpec {
    fn default() -> Self {
        Self {
            title: "SIDE A — SYNTH MIX 94".into(),
            progress: 0.38,
            accent: Color::rgba(0.96, 0.56, 0.18, 1.0),
        }
    }
}

fn paint_spoked_reel(ctx: &mut DrawCtx<'_>, center: (f32, f32), tape_r: f32, angle: f32) {
    let (cx, cy) = center;
    // Outer magnetic tape pack + white hub ring + 3 rotating spokes.
    ctx.circle(cx, cy, tape_r, Color::rgba(0.18, 0.12, 0.10, 1.0));
    ctx.circle(cx, cy, 13.0, Color::rgba(0.86, 0.88, 0.90, 1.0));
    ctx.circle(cx, cy, 7.0, Color::rgba(0.08, 0.09, 0.11, 1.0));
    for i in 0..3 {
        let a = angle + (i as f32) * (PI * 2.0 / 3.0);
        ctx.line(
            cx + a.cos() * 7.0,
            cy + a.sin() * 7.0,
            cx + a.cos() * 13.0,
            cy + a.sin() * 13.0,
            2.4,
            Color::rgba(0.12, 0.13, 0.16, 1.0),
        );
    }
}

/// Paints a retro cassette shell with counter-rotating reels whose tape packs grow/shrink with progress.
pub fn paint_cassette_transport(ctx: &mut DrawCtx<'_>, spec: &CassetteTransportSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.11, 0.12, 0.14, 1.0), 10.0);

    let p = spec.progress.clamp(0.0, 1.0);
    let pad = 12.0;
    let w = (rect.width - pad * 2.0).max(80.0);

    // Top paper label strip.
    ctx.rounded_rect(pad, pad, w, 24.0, 4.0, Color::rgba(0.92, 0.88, 0.78, 1.0));
    ctx.rounded_rect(pad, pad + 18.0, w, 6.0, 2.0, spec.accent);
    ctx.text(pad + 8.0, pad + 2.0, w - 70.0, 16.0, &spec.title, 10.0, Color::rgba(0.12, 0.12, 0.14, 1.0));
    let counter = format!("{:03}", (p * 999.0).round() as u32);
    ctx.text_right(pad + w - 56.0, pad + 2.0, 48.0, 16.0, counter, 10.5, Color::rgba(0.12, 0.12, 0.15, 1.0));

    // Recessed smoke-tinted reel window.
    let win_y = pad + 32.0;
    let win_h = (rect.height - win_y - 30.0).max(52.0);
    ctx.rounded_rect(pad + 10.0, win_y, w - 20.0, win_h, 8.0, Color::rgba(0.05, 0.06, 0.07, 1.0));

    let cy = win_y + win_h * 0.5;
    let left_x = rect.width * 0.30;
    let right_x = rect.width * 0.70;
    let max_r = (win_h * 0.44).clamp(16.0, 34.0);
    let min_r = 16.0;
    let left_r = max_r - p * (max_r - min_r);
    let right_r = min_r + p * (max_r - min_r);
    let spin = p * PI * 14.0;

    paint_spoked_reel(ctx, (left_x, cy), left_r, -spin);
    paint_spoked_reel(ctx, (right_x, cy), right_r, -spin * 1.25);

    // Bottom scrub bar.
    let bar_y = rect.height - 18.0;
    ctx.rounded_rect(pad, bar_y, w, 6.0, 3.0, Color::rgba(0.20, 0.22, 0.26, 1.0));
    ctx.rounded_rect(pad, bar_y, (w * p).max(6.0), 6.0, 3.0, spec.accent);
}

/// Interactive cassette tape transport: drag horizontally or scroll to scrub playback position.
pub fn cassette_transport_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: CassetteTransportSpec,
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
            paint_cassette_transport(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, rect, .. }
            | CanvasPointerEvent::Drag { x, rect, .. } => {
                cur = ((x - 12.0) / (rect.width - 24.0).max(1.0)).clamp(0.0, 1.0);
                on_progress(cur);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                cur = (cur - dy.signum() * 0.04).clamp(0.0, 1.0);
                on_progress(cur);
            }
            _ => {}
        },
    )
}

/// Visual configuration for a CRT oscilloscope / XY Lissajous phosphor scope.
#[derive(Debug, Clone)]
pub struct OscilloscopeSpec {
    /// `true` renders an XY Lissajous figure; `false` renders a triggered time-domain waveform.
    pub lissajous: bool,
    pub phase: f32,
    pub freq_ratio: f32,
    pub phosphor: Color,
}

impl Default for OscilloscopeSpec {
    fn default() -> Self {
        Self {
            lissajous: true,
            phase: 0.75,
            freq_ratio: 3.0,
            phosphor: Color::rgba(0.20, 0.98, 0.62, 1.0),
        }
    }
}

/// Paints a dark CRT graticule with glowing phosphor waveform or XY Lissajous trace.
pub fn paint_oscilloscope(ctx: &mut DrawCtx<'_>, spec: &OscilloscopeSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.03, 0.06, 0.05, 1.0), 10.0);

    let pad = 12.0;
    let w = (rect.width - pad * 2.0).max(40.0);
    let h = (rect.height - pad * 2.0).max(40.0);
    let p = spec.phosphor;

    // 8x6 CRT graticule grid.
    let grid_col = Color::rgba(p.r, p.g, p.b, 0.14);
    for ix in 0..=8 {
        let gx = pad + w * (ix as f32 / 8.0);
        ctx.hairline(gx, pad, gx, pad + h, grid_col);
    }
    for iy in 0..=6 {
        let gy = pad + h * (iy as f32 / 6.0);
        ctx.hairline(pad, gy, pad + w, gy, grid_col);
    }

    // Phosphor trace points.
    let samples = 120usize;
    let mut pts = Vec::with_capacity(samples + 1);
    let cx = pad + w * 0.5;
    let cy = pad + h * 0.5;
    let rx = w * 0.42;
    let ry = h * 0.40;
    for i in 0..=samples {
        let t = (i as f32 / samples as f32) * PI * 2.0;
        let (x, y) = if spec.lissajous {
            (
                cx + (t * 2.0 + spec.phase).sin() * rx,
                cy + (t * spec.freq_ratio).sin() * ry,
            )
        } else {
            let x = pad + (i as f32 / samples as f32) * w;
            let wave = (t * spec.freq_ratio + spec.phase).sin() * 0.72
                + (t * spec.freq_ratio * 2.0).sin() * 0.22;
            (x, cy - wave * ry)
        };
        pts.push((x, y));
    }

    // Soft bloom pass + crisp core phosphor beam.
    ctx.polyline(&pts, 5.0, Color::rgba(p.r, p.g, p.b, 0.22));
    ctx.polyline(&pts, 1.8, p);

    let mode_lbl = if spec.lissajous { "XY LISSAJOUS" } else { "TRIG WAVE" };
    ctx.text(pad + 4.0, pad + 2.0, 96.0, 12.0, mode_lbl, 8.5, Color::rgba(p.r, p.g, p.b, 0.85));
}

/// Interactive oscilloscope: click to toggle XY Lissajous vs Triggered Wave, scroll to shift phase.
pub fn oscilloscope_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: OscilloscopeSpec,
    mut on_change: impl FnMut(bool, f32) + 'static,
) -> impl View {
    let mut lissajous = spec.lissajous;
    let mut phase = spec.phase;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_oscilloscope(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { .. } => {
                lissajous = !lissajous;
                on_change(lissajous, phase);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                phase += dy.signum() * 0.25;
                on_change(lissajous, phase);
            }
            _ => {}
        },
    )
}
