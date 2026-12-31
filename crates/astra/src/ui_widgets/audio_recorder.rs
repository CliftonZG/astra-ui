//! Audio recorder state machine, live/static bar waveform renderer, and declarative widget.

use crate::ui::{button, container, hstack, progress_bar, text, vstack};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_platform::os_services::audio_in::compute_rms_peak;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};

/// Lifecycle phase of an [`AudioRecorderState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecorderPhase {
    #[default]
    Idle,
    Recording,
    Paused,
    Stopped,
}

impl RecorderPhase {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Ready",
            Self::Recording => "Recording",
            Self::Paused => "Paused",
            Self::Stopped => "Recorded",
        }
    }
}

/// Stateful controller for recording audio peaks, playback scrubbing, and trim ranges.
#[derive(Debug, Clone)]
pub struct AudioRecorderState {
    pub phase: RecorderPhase,
    pub elapsed_secs: f32,
    pub rms_level: f32,
    pub peak_level: f32,
    /// Normalized bar peaks (`0.0..=1.0`) captured over time.
    pub peaks: Vec<f32>,
    pub max_peaks: usize,
    /// Normalized playback/scrub playhead (`0.0..=1.0`).
    pub progress: f32,
    /// Optional trim range start (`0.0..=1.0`).
    pub trim_start: f32,
    /// Optional trim range end (`0.0..=1.0`).
    pub trim_end: f32,
}

impl Default for AudioRecorderState {
    fn default() -> Self {
        Self::new(240)
    }
}

impl AudioRecorderState {
    #[must_use]
    pub fn new(max_peaks: usize) -> Self {
        Self {
            phase: RecorderPhase::Idle,
            elapsed_secs: 0.0,
            rms_level: 0.0,
            peak_level: 0.0,
            peaks: Vec::new(),
            max_peaks: max_peaks.max(16),
            progress: 0.0,
            trim_start: 0.0,
            trim_end: 1.0,
        }
    }

    pub fn start(&mut self) {
        if self.phase == RecorderPhase::Stopped {
            self.reset();
        }
        self.phase = RecorderPhase::Recording;
    }

    pub fn pause(&mut self) {
        if self.phase == RecorderPhase::Recording {
            self.phase = RecorderPhase::Paused;
        }
    }

    pub fn resume(&mut self) {
        if self.phase == RecorderPhase::Paused {
            self.phase = RecorderPhase::Recording;
        }
    }

    pub fn stop(&mut self) {
        if matches!(self.phase, RecorderPhase::Recording | RecorderPhase::Paused) {
            self.phase = RecorderPhase::Stopped;
            self.rms_level = 0.0;
            self.peak_level = 0.0;
        }
    }

    pub fn reset(&mut self) {
        self.phase = RecorderPhase::Idle;
        self.elapsed_secs = 0.0;
        self.rms_level = 0.0;
        self.peak_level = 0.0;
        self.peaks.clear();
        self.progress = 0.0;
        self.trim_start = 0.0;
        self.trim_end = 1.0;
    }

    /// Ingests raw PCM `f32` samples while recording, updating RMS/peak meters and bar history.
    pub fn push_samples(&mut self, samples: &[f32], dt_secs: f32) {
        if self.phase != RecorderPhase::Recording {
            return;
        }
        let (rms, peak) = compute_rms_peak(samples);
        self.rms_level = rms;
        self.peak_level = peak;
        self.elapsed_secs += dt_secs.max(0.0);
        self.push_peak_value(peak);
    }

    /// Directly appends a normalized peak level (`0.0..=1.0`) while recording.
    pub fn push_peak(&mut self, level: f32, dt_secs: f32) {
        if self.phase != RecorderPhase::Recording {
            return;
        }
        let clamped = level.clamp(0.0, 1.0);
        self.peak_level = clamped;
        self.rms_level = (clamped * 0.72).clamp(0.0, 1.0);
        self.elapsed_secs += dt_secs.max(0.0);
        self.push_peak_value(clamped);
    }

    fn push_peak_value(&mut self, peak: f32) {
        if self.peaks.len() >= self.max_peaks {
            self.peaks.remove(0);
        }
        self.peaks.push(peak.clamp(0.0, 1.0));
    }

    /// Sets the normalized playhead/scrub position clamped to `[trim_start, trim_end]`.
    pub fn set_progress(&mut self, progress: f32) {
        self.progress = progress.clamp(self.trim_start, self.trim_end);
    }

    /// Formats `elapsed_secs` as `MM:SS.d`.
    #[must_use]
    pub fn formatted_elapsed(&self) -> String {
        let total_tenths = (self.elapsed_secs.max(0.0) * 10.0).round() as u64;
        let mins = total_tenths / 600;
        let secs = (total_tenths % 600) / 10;
        let tenths = total_tenths % 10;
        format!("{mins:02}:{secs:02}.{tenths}")
    }
}

/// Downsamples `peaks` into exactly `bar_count` normalized bars (`0.0..=1.0`).
#[must_use]
pub fn downsample_peaks(peaks: &[f32], bar_count: usize) -> Vec<f32> {
    if bar_count == 0 {
        return Vec::new();
    }
    if peaks.is_empty() {
        return vec![0.0; bar_count];
    }
    (0..bar_count)
        .map(|i| {
            let start = i * peaks.len() / bar_count;
            let end = ((i + 1) * peaks.len() / bar_count).max(start + 1).min(peaks.len());
            peaks[start..end]
                .iter()
                .copied()
                .fold(0.0_f32, |acc, v| acc.max(v.clamp(0.0, 1.0)))
        })
        .collect()
}

/// Style palette for [`paint_audio_waveform`].
#[derive(Debug, Clone, Copy)]
pub struct AudioWaveformStyle {
    pub played: Color,
    pub unplayed: Color,
    pub playhead: Color,
    pub trim_shade: Color,
    pub bar_gap_px: f32,
}

impl AudioWaveformStyle {
    #[must_use]
    pub fn from_theme(theme: &ThemeTokens) -> Self {
        Self {
            played: theme.accent,
            unplayed: Color::rgba(theme.foreground.r, theme.foreground.g, theme.foreground.b, 0.28),
            playhead: Color::rgba(1.0, 1.0, 1.0, 0.92),
            trim_shade: Color::rgba(0.0, 0.0, 0.0, 0.35),
            bar_gap_px: 2.0,
        }
    }
}

/// Paints a symmetric mirrored bar waveform with played/unplayed split, trim shading, and playhead.
pub fn paint_audio_waveform(
    ctx: &mut DrawCtx<'_>,
    peaks: &[f32],
    progress: f32,
    trim: (f32, f32),
    style: AudioWaveformStyle,
) {
    let rect = ctx.rect;
    let pad_x = 8.0_f32.min(rect.width * 0.05);
    let pad_y = 8.0_f32.min(rect.height * 0.12);
    let inner_w = (rect.width - pad_x * 2.0).max(4.0);
    let inner_h = (rect.height - pad_y * 2.0).max(4.0);
    let slot_w = 5.0_f32;
    let bar_count = (inner_w / slot_w).floor().max(1.0) as usize;
    let bar_w = (slot_w - style.bar_gap_px).max(1.5);
    let mid_y = pad_y + inner_h * 0.5;
    let bars = downsample_peaks(peaks, bar_count);
    let prog = progress.clamp(0.0, 1.0);
    let (t0, t1) = (trim.0.clamp(0.0, 1.0), trim.1.clamp(0.0, 1.0).max(trim.0.clamp(0.0, 1.0)));

    for (i, amp) in bars.iter().enumerate() {
        let frac = (i as f32 + 0.5) / bar_count as f32;
        let half_h = (amp * inner_h * 0.48).max(1.5);
        let x = pad_x + i as f32 * (inner_w / bar_count as f32);
        let color = if frac <= prog {
            style.played
        } else {
            style.unplayed
        };
        let r = bar_w * 0.5;
        ctx.rounded_rect(x, mid_y - half_h, bar_w, half_h * 2.0, r, color);
    }

    if t0 > 0.005 {
        ctx.rounded_rect(pad_x, pad_y, inner_w * t0, inner_h, 0.0, style.trim_shade);
    }
    if t1 < 0.995 {
        let sx = pad_x + inner_w * t1;
        ctx.rounded_rect(sx, pad_y, inner_w * (1.0 - t1), inner_h, 0.0, style.trim_shade);
    }

    let px = pad_x + inner_w * prog;
    ctx.rounded_rect(px - 1.0, pad_y * 0.5, 2.0, rect.height - pad_y, 1.0, style.playhead);
}

/// Declarative audio recorder control strip with elapsed timer, live level meter, and transport buttons.
#[must_use]
pub fn audio_recorder_view(state: &AudioRecorderState, theme: &ThemeTokens) -> ViewNode {
    let transport = match state.phase {
        RecorderPhase::Idle => hstack(8.0)
            .push(
                button("Record")
                    .style(ButtonStyle::Destructive)
                    .on_click_id("audio:record"),
            ),
        RecorderPhase::Recording => hstack(8.0)
            .push(
                button("Pause")
                    .style(ButtonStyle::Secondary)
                    .on_click_id("audio:pause"),
            )
            .push(
                button("Stop")
                    .style(ButtonStyle::Primary)
                    .on_click_id("audio:stop"),
            ),
        RecorderPhase::Paused => hstack(8.0)
            .push(
                button("Resume")
                    .style(ButtonStyle::Destructive)
                    .on_click_id("audio:resume"),
            )
            .push(
                button("Stop")
                    .style(ButtonStyle::Primary)
                    .on_click_id("audio:stop"),
            ),
        RecorderPhase::Stopped => hstack(8.0)
            .push(
                button("Re-record")
                    .style(ButtonStyle::Destructive)
                    .on_click_id("audio:record"),
            )
            .push(
                button("Discard")
                    .style(ButtonStyle::Ghost)
                    .on_click_id("audio:discard"),
            ),
    };

    let meter_color = if state.peak_level >= 0.9 {
        theme.danger()
    } else if state.peak_level >= 0.7 {
        theme.warning()
    } else {
        theme.success()
    };

    let mut next_id = 1u64;
    container(
        vstack(10.0)
            .push(
                hstack(12.0)
                    .push(text(state.phase.label()).font_size(13.0).bold())
                    .push(text(state.formatted_elapsed()).font_size(13.0))
                    .push(transport),
            )
            .push(progress_bar(state.rms_level).color(meter_color).fill_width()),
    )
    .pad(12.0)
    .rounded(theme.radius_md())
    .background(theme.surface)
    .border(1.0, theme.border())
    .into_node(&mut next_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorder_lifecycle_and_downsampling() {
        let mut st = AudioRecorderState::new(32);
        assert_eq!(st.phase, RecorderPhase::Idle);
        st.start();
        assert_eq!(st.phase, RecorderPhase::Recording);
        st.push_samples(&[0.0, 0.5, -0.8, 0.2], 0.1);
        assert_eq!(st.peaks.len(), 1);
        assert!((st.peak_level - 0.8).abs() < 1e-5);
        assert_eq!(st.formatted_elapsed(), "00:00.1");

        st.pause();
        st.push_peak(1.0, 0.5);
        assert_eq!(st.peaks.len(), 1, "ignores peaks while paused");

        st.resume();
        st.push_peak(0.4, 0.2);
        assert_eq!(st.peaks.len(), 2);

        st.stop();
        assert_eq!(st.phase, RecorderPhase::Stopped);
        assert_eq!(st.peak_level, 0.0);

        let bars = downsample_peaks(&st.peaks, 4);
        assert_eq!(bars.len(), 4);
        assert!((bars[0] - 0.8).abs() < 1e-5);

        let theme = ThemeTokens::dark();
        let node = audio_recorder_view(&st, &theme);
        assert_eq!(node.kind, "Container");
    }
}
