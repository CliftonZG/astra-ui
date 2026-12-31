//! Guitar chord fretboard diagram and thermal waterfall spectrogram.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;

/// Visual configuration for a 6-string guitar chord fretboard diagram.
#[derive(Debug, Clone)]
pub struct FretboardSpec {
    pub chord_name: String,
    /// Per-string fret (`-1` = muted `X`, `0` = open `O`, `1..=5` = fretted finger dot).
    pub frets: [i8; 6],
    pub accent: Color,
}

impl Default for FretboardSpec {
    fn default() -> Self {
        Self {
            chord_name: "C MAJOR".into(),
            frets: [-1, 3, 2, 0, 1, 0],
            accent: Color::rgba(0.28, 0.80, 0.98, 1.0),
        }
    }
}

/// Paints a 6-string guitar chord diagram with nut, frets, finger dots, and `O`/`X` markers.
pub fn paint_fretboard(ctx: &mut DrawCtx<'_>, spec: &FretboardSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.07, 0.08, 0.10, 1.0), 10.0);

    ctx.text_center(0.0, 6.0, rect.width, 16.0, &spec.chord_name, 12.0, Color::rgba(0.96, 0.97, 0.99, 1.0));

    let pad_x = 28.0;
    let top_y = 40.0;
    let w = (rect.width - pad_x * 2.0).max(80.0);
    let h = (rect.height - top_y - 18.0).max(80.0);
    let str_gap = w / 5.0;
    let fret_gap = h / 4.0;

    // Rosewood fretboard + ivory nut bar.
    ctx.rounded_rect(pad_x - 4.0, top_y, w + 8.0, h, 4.0, Color::rgba(0.18, 0.12, 0.09, 1.0));
    ctx.rounded_rect(pad_x - 4.0, top_y - 3.0, w + 8.0, 5.0, 1.5, Color::rgba(0.92, 0.90, 0.84, 1.0));

    // 4 horizontal fret wires + 6 vertical strings.
    for f in 1..=4 {
        let fy = top_y + f as f32 * fret_gap;
        ctx.line(pad_x - 2.0, fy, pad_x + w + 2.0, fy, 1.6, Color::rgba(0.76, 0.78, 0.82, 0.7));
    }
    for s in 0..6 {
        let sx = pad_x + s as f32 * str_gap;
        let thick = 2.2 - s as f32 * 0.24;
        ctx.line(sx, top_y, sx, top_y + h, thick, Color::rgba(0.84, 0.82, 0.76, 0.85));

        let fret = spec.frets[s];
        if fret < 0 {
            ctx.text_center(sx - 8.0, top_y - 18.0, 16.0, 13.0, "X", 9.5, Color::rgba(0.94, 0.36, 0.34, 0.95));
        } else if fret == 0 {
            ctx.text_center(sx - 8.0, top_y - 18.0, 16.0, 13.0, "O", 9.5, Color::rgba(0.28, 0.92, 0.56, 0.95));
        } else if fret <= 4 {
            let fy = top_y + (fret as f32 - 0.5) * fret_gap;
            ctx.circle(sx, fy, 7.5, spec.accent);
        }
    }
}

/// Interactive chord fretboard: click or scroll to cycle chord voicings.
pub fn fretboard_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: FretboardSpec,
    mut on_cycle: impl FnMut() + 'static,
) -> impl View {
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_fretboard(&mut ctx, &paint_spec);
        },
        move |ev| {
            if matches!(ev, CanvasPointerEvent::Down { .. } | CanvasPointerEvent::Wheel { .. }) {
                on_cycle();
            }
        },
    )
}

/// Visual configuration for a scrolling 2D thermal waterfall spectrogram.
#[derive(Debug, Clone)]
pub struct SpectrogramSpec {
    pub cols: usize,
    pub rows: usize,
    /// Normalized intensity values `0.0..=1.0` (`rows * cols`).
    pub bins: Vec<f32>,
}

impl Default for SpectrogramSpec {
    fn default() -> Self {
        let cols = 24;
        let rows = 12;
        let mut bins = Vec::with_capacity(cols * rows);
        for r in 0..rows {
            for c in 0..cols {
                let u = c as f32 / cols as f32;
                let v = r as f32 / rows as f32;
                let wave = ((u * 9.0 + v * 3.0).sin() * 0.5 + 0.5) * (1.0 - v * 0.45);
                let peak = (-((u - 0.35).powi(2) * 28.0)).exp() * 0.65;
                bins.push((wave * 0.55 + peak).clamp(0.0, 1.0));
            }
        }
        Self { cols, rows, bins }
    }
}

fn thermal_color(t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    if t < 0.33 {
        let k = t / 0.33;
        Color::rgba(0.06 + k * 0.34, 0.04 + k * 0.04, 0.16 + k * 0.42, 1.0)
    } else if t < 0.66 {
        let k = (t - 0.33) / 0.33;
        Color::rgba(0.40 + k * 0.55, 0.08 + k * 0.34, 0.58 - k * 0.42, 1.0)
    } else {
        let k = (t - 0.66) / 0.34;
        Color::rgba(0.95 + k * 0.05, 0.42 + k * 0.54, 0.16 + k * 0.64, 1.0)
    }
}

/// Paints a 2D frequency-vs-time thermal waterfall spectrogram with frequency axis labels.
pub fn paint_spectrogram(ctx: &mut DrawCtx<'_>, spec: &SpectrogramSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.05, 0.05, 0.07, 1.0), 10.0);

    let pad_x = 10.0;
    let top_y = 22.0;
    let w = (rect.width - pad_x * 2.0).max(40.0);
    let h = (rect.height - top_y - 18.0).max(40.0);
    let cols = spec.cols.max(1);
    let rows = spec.rows.max(1);
    let cw = w / cols as f32;
    let rh = h / rows as f32;

    ctx.text(pad_x, 5.0, w, 13.0, "WATERFALL SPECTROGRAM  (20Hz – 20kHz)", 9.0, Color::rgba(0.84, 0.88, 0.94, 0.92));

    for r in 0..rows {
        for c in 0..cols {
            let v = spec.bins.get(r * cols + c).copied().unwrap_or(0.0);
            ctx.rounded_rect(
                pad_x + c as f32 * cw,
                top_y + r as f32 * rh,
                cw + 0.5,
                rh + 0.5,
                1.0,
                thermal_color(v),
            );
        }
    }
    ctx.text(pad_x, rect.height - 15.0, 50.0, 12.0, "60Hz", 8.0, Color::rgba(0.76, 0.80, 0.86, 0.85));
    ctx.text_center(pad_x, rect.height - 15.0, w, 12.0, "1kHz", 8.0, Color::rgba(0.76, 0.80, 0.86, 0.85));
    ctx.text_right(pad_x + w - 50.0, rect.height - 15.0, 50.0, 12.0, "16kHz", 8.0, Color::rgba(0.76, 0.80, 0.86, 0.85));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::music_sequencer::{
        paint_step_sequencer, paint_vinyl_turntable, StepSequencerSpec, VinylTurntableSpec,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn music_sequencer_emit_geometry() {
        let mut dl = DisplayList::default();
        let rect = Rect { x: 0.0, y: 0.0, width: 320.0, height: 180.0 };
        let mut ctx = DrawCtx::new(rect, &mut dl, None);
        paint_step_sequencer(&mut ctx, &StepSequencerSpec::default());
        paint_vinyl_turntable(&mut ctx, &VinylTurntableSpec::default());
        paint_fretboard(&mut ctx, &FretboardSpec::default());
        paint_spectrogram(&mut ctx, &SpectrogramSpec::default());
        assert!(dl.commands.len() >= 100);
    }
}
