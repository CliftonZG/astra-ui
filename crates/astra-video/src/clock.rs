//! Audio-master presentation timestamp (PTS) synchronization clock.

use serde::{Deserialize, Serialize};

/// Presentation decision computed by [`VideoClock::evaluate`] for a decoded video frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClockDecision {
    /// Frame PTS is within tolerance of the audio master clock and should be presented now.
    Present,
    /// Frame PTS lags behind the audio master clock beyond the drop threshold.
    Drop { late_by_ms: u64 },
    /// Frame PTS is ahead of the audio master clock; keep showing the previous frame.
    Repeat { early_by_ms: u64 },
}

/// Audio-master PTS clock helper with drift, drop, and repeat evaluation.
///
/// Tracks the master playback clock in milliseconds and compares candidate video frame
/// timestamps against configurable late (`drop_threshold_ms`) and early (`repeat_threshold_ms`)
/// windows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoClock {
    master_pts_ms: u64,
    drop_threshold_ms: u64,
    repeat_threshold_ms: u64,
    rate: f64,
    paused: bool,
}

impl Default for VideoClock {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoClock {
    /// Default threshold (ms) behind master clock before a frame is dropped.
    pub const DEFAULT_DROP_THRESHOLD_MS: u64 = 40;
    /// Default threshold (ms) ahead of master clock before a frame is held/repeated.
    pub const DEFAULT_REPEAT_THRESHOLD_MS: u64 = 16;

    /// Creates a new audio-master clock starting at `0 ms` with default sync tolerances.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            master_pts_ms: 0,
            drop_threshold_ms: Self::DEFAULT_DROP_THRESHOLD_MS,
            repeat_threshold_ms: Self::DEFAULT_REPEAT_THRESHOLD_MS,
            rate: 1.0,
            paused: true,
        }
    }

    /// Creates a clock with explicit late-drop and early-repeat thresholds in milliseconds.
    #[must_use]
    pub const fn with_thresholds(drop_threshold_ms: u64, repeat_threshold_ms: u64) -> Self {
        Self {
            master_pts_ms: 0,
            drop_threshold_ms,
            repeat_threshold_ms,
            rate: 1.0,
            paused: true,
        }
    }

    /// Updates the master clock from the authoritative audio stream PTS.
    pub fn set_audio_pts_ms(&mut self, pts_ms: u64) {
        self.master_pts_ms = pts_ms;
    }

    /// Advances the master clock by `delta_ms` scaled by `rate` when unpaused.
    pub fn advance_ms(&mut self, delta_ms: u64) {
        if self.paused || delta_ms == 0 {
            return;
        }
        let scaled = ((delta_ms as f64) * self.rate).round().max(0.0) as u64;
        self.master_pts_ms = self.master_pts_ms.saturating_add(scaled);
    }

    /// Resets the master clock to `pts_ms` (e.g. after a seek).
    pub fn reset(&mut self, pts_ms: u64) {
        self.master_pts_ms = pts_ms;
    }

    /// Returns the current audio-master presentation timestamp in milliseconds.
    #[must_use]
    pub const fn master_pts_ms(&self) -> u64 {
        self.master_pts_ms
    }

    /// Sets whether the clock is paused.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Returns `true` when the clock is paused.
    #[must_use]
    pub const fn is_paused(&self) -> bool {
        self.paused
    }

    /// Sets playback speed multiplier, clamped to `[0.25, 4.0]`.
    pub fn set_rate(&mut self, rate: f64) {
        if rate.is_finite() {
            self.rate = rate.clamp(0.25, 4.0);
        }
    }

    /// Returns the current playback speed multiplier.
    #[must_use]
    pub const fn rate(&self) -> f64 {
        self.rate
    }

    /// Computes signed drift `frame_pts_ms - master_pts_ms` in milliseconds.
    ///
    /// Negative values mean the video frame is late; positive values mean it is early.
    #[must_use]
    pub fn drift_ms(&self, frame_pts_ms: u64) -> i64 {
        let frame = i128::from(frame_pts_ms);
        let master = i128::from(self.master_pts_ms);
        (frame - master).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    /// Evaluates whether a frame at `frame_pts_ms` should be presented, dropped, or repeated.
    #[must_use]
    pub fn evaluate(&self, frame_pts_ms: u64) -> ClockDecision {
        let drift = self.drift_ms(frame_pts_ms);
        let drop_limit = i64::try_from(self.drop_threshold_ms).unwrap_or(i64::MAX);
        let repeat_limit = i64::try_from(self.repeat_threshold_ms).unwrap_or(i64::MAX);
        if drift < -drop_limit {
            ClockDecision::Drop {
                late_by_ms: drift.unsigned_abs(),
            }
        } else if drift > repeat_limit {
            ClockDecision::Repeat {
                early_by_ms: drift as u64,
            }
        } else {
            ClockDecision::Present
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_evaluates_present_drop_and_repeat() {
        let mut clock = VideoClock::with_thresholds(30, 15);
        clock.set_audio_pts_ms(1_000);

        assert_eq!(clock.drift_ms(1_000), 0);
        assert_eq!(clock.evaluate(1_000), ClockDecision::Present);
        assert_eq!(clock.evaluate(970), ClockDecision::Present);
        assert_eq!(clock.evaluate(1_015), ClockDecision::Present);

        assert_eq!(clock.evaluate(950), ClockDecision::Drop { late_by_ms: 50 });
        assert_eq!(
            clock.evaluate(1_040),
            ClockDecision::Repeat { early_by_ms: 40 }
        );
    }

    #[test]
    fn clock_advances_with_rate_and_respects_pause() {
        let mut clock = VideoClock::new();
        clock.advance_ms(100);
        assert_eq!(clock.master_pts_ms(), 0);

        clock.set_paused(false);
        clock.set_rate(2.0);
        clock.advance_ms(50);
        assert_eq!(clock.master_pts_ms(), 100);

        clock.reset(250);
        assert_eq!(clock.master_pts_ms(), 250);
    }
}
