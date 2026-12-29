//! Multi-Channel Sweeping Oscilloscope & ICU Vital-Signs Waveform Monitor (ECG / SpO2 / Resp).

use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};

/// One sweeping telemetry or physiological signal channel.
#[derive(Debug, Clone, PartialEq)]
pub struct WaveformChannel {
    pub name: String,
    pub unit: String,
    pub color: Color,
    pub samples: Vec<f32>,
    pub min_val: f32,
    pub max_val: f32,
    pub write_cursor: usize,
}

impl WaveformChannel {
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        unit: impl Into<String>,
        color: impl Into<Color>,
        capacity: usize,
        min_val: f32,
        max_val: f32,
    ) -> Self {
        Self {
            name: name.into(),
            unit: unit.into(),
            color: color.into(),
            samples: vec![0.0; capacity.max(16)],
            min_val,
            max_val: max_val.max(min_val + 0.001),
            write_cursor: 0,
        }
    }

    /// Writes `value` into the ring buffer at `write_cursor` and advances the sweep head.
    pub fn push_sample(&mut self, value: f32) {
        if self.samples.is_empty() {
            return;
        }
        self.samples[self.write_cursor] = value;
        self.write_cursor = (self.write_cursor + 1) % self.samples.len();
    }

    #[must_use]
    pub fn latest_value(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let idx = (self.write_cursor + self.samples.len() - 1) % self.samples.len();
        self.samples[idx]
    }

    #[must_use]
    pub fn peak_to_peak(&self) -> f32 {
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for &s in &self.samples {
            lo = lo.min(s);
            hi = hi.max(s);
        }
        if lo.is_finite() && hi.is_finite() { hi - lo } else { 0.0 }
    }
}

/// Multi-channel oscilloscope / ICU waveform monitor state.
#[derive(Debug, Clone)]
pub struct WaveformMonitorState {
    pub title: String,
    pub channels: Vec<WaveformChannel>,
    pub trigger_level: f32,
    pub alarm_active: bool,
}

impl WaveformMonitorState {
    #[must_use]
    pub fn new(title: impl Into<String>, channels: Vec<WaveformChannel>) -> Self {
        Self { title: title.into(), channels, trigger_level: 0.5, alarm_active: false }
    }
}

/// Generates a synthetic P-QRS-T ECG complex for normalized phase `p` in `[0.0, 1.0)`.
#[must_use]
pub fn synthetic_ecg_sample(phase: f32) -> f32 {
    let p = phase.rem_euclid(1.0);
    let gauss = |center: f32, width: f32, amp: f32| -> f32 {
        let d = (p - center) / width;
        amp * (-0.5 * d * d).exp()
    };
    gauss(0.18, 0.028, 0.18)
        + gauss(0.32, 0.010, -0.15)
        + gauss(0.35, 0.012, 1.00)
        + gauss(0.38, 0.012, -0.25)
        + gauss(0.58, 0.045, 0.30)
}

/// Paints the stacked multi-channel phosphor waveform monitor onto `ctx`.
pub fn paint_waveform_monitor(
    ctx: &mut DrawCtx<'_>,
    state: &WaveformMonitorState,
    _theme: &ThemeTokens,
) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    let bg = if state.alarm_active {
        Color::rgba(0.16, 0.05, 0.06, 1.0)
    } else {
        Color::rgba(0.04, 0.06, 0.08, 1.0)
    };
    ctx.clear(bg, 8.0);

    let pad_top = 22.0;
    ctx.text(10.0, 5.0, w - 20.0, 14.0, &state.title, 11.0, Color::rgba(0.84, 0.90, 0.96, 1.0));

    let n_ch = state.channels.len().max(1);
    let lane_h = ((h - pad_top - 8.0) / n_ch as f32).max(40.0);
    let plot_x = 10.0;
    let plot_w = (w - 110.0).max(60.0);
    let grid_col = Color::rgba(0.12, 0.22, 0.18, 0.55);

    for (ci, ch) in state.channels.iter().enumerate() {
        let top = pad_top + ci as f32 * lane_h;
        let mid_y = top + lane_h * 0.5;
        ctx.line(plot_x, top, plot_x + plot_w, top, 1.0, grid_col);
        ctx.line(plot_x, mid_y, plot_x + plot_w, mid_y, 1.0, grid_col);

        let n = ch.samples.len();
        if n >= 2 {
            let step = plot_w / (n - 1) as f32;
            let span = (ch.max_val - ch.min_val).max(0.001);
            let y_of = |v: f32| {
                let norm = ((v - ch.min_val) / span).clamp(0.0, 1.0);
                top + (1.0 - norm) * (lane_h - 10.0) + 5.0
            };
            for i in 1..n {
                // Erase gap right ahead of sweep head (classic ICU monitor look).
                let dist = (i + n - ch.write_cursor) % n;
                if dist < 4 {
                    continue;
                }
                let x0 = plot_x + (i - 1) as f32 * step;
                let x1 = plot_x + i as f32 * step;
                ctx.line(x0, y_of(ch.samples[i - 1]), x1, y_of(ch.samples[i]), 1.8, ch.color);
            }
            let head_x = plot_x + ch.write_cursor as f32 * step;
            ctx.circle(head_x, y_of(ch.latest_value()), 3.0, Color::WHITE);
        }

        // Right-side digital readout.
        let rx = plot_x + plot_w + 10.0;
        ctx.text(rx, top + 6.0, 92.0, 14.0, &ch.name, 10.5, ch.color);
        ctx.text(rx, top + 22.0, 92.0, 18.0, format!("{:.2} {}", ch.latest_value(), ch.unit), 12.0, Color::WHITE);
    }
}
