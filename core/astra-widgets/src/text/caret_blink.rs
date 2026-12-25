//! Configurable text caret blinking (`Hard`, `Smooth` fade-in/out, and `Solid`).
//!
//! Designed for low idle CPU usage: [`CaretBlinkState::next_wakeup_secs`] returns the exact
//! delay until the next visible change so event loops sleep on `ControlFlow::WaitUntil`.

use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// Visual blinking curve for a text caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CaretBlinkMode {
    /// Classic crisp on/off step blink.
    #[default]
    Hard,
    /// Smooth cosine-eased fade-in and fade-out blink (macOS / SwiftUI style).
    Smooth,
    /// Always visible with no blinking wakeups.
    Solid,
}

/// Time-driven caret blink controller shared across text inputs and code editors.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CaretBlinkState {
    pub mode: CaretBlinkMode,
    /// Duration of each visible/hidden phase in seconds (default `0.53`).
    pub interval_secs: f64,
    /// Transition duration for fade-in and fade-out in [`CaretBlinkMode::Smooth`] (default `0.18`).
    pub fade_secs: f64,
    /// Time the caret remains solid after [`CaretBlinkState::reset`] (default `0.45`).
    pub solid_hold_secs: f64,
    #[serde(skip)]
    reset_at_secs: f64,
}

impl Default for CaretBlinkState {
    fn default() -> Self {
        Self::new(CaretBlinkMode::Hard)
    }
}

impl CaretBlinkState {
    /// Creates a caret blink state with standard macOS timing defaults.
    #[must_use]
    pub const fn new(mode: CaretBlinkMode) -> Self {
        Self {
            mode,
            interval_secs: 0.53,
            fade_secs: 0.18,
            solid_hold_secs: 0.45,
            reset_at_secs: 0.0,
        }
    }

    /// Resets the caret to solid full opacity (call on typing, caret move, or focus gain).
    pub fn reset(&mut self, now_secs: f64) {
        if now_secs.is_finite() {
            self.reset_at_secs = now_secs;
        }
    }

    /// Computes the caret opacity (`0.0..=1.0`) at `now_secs`.
    #[must_use]
    pub fn opacity(&self, now_secs: f64) -> f32 {
        if self.mode == CaretBlinkMode::Solid {
            return 1.0;
        }
        let elapsed = (now_secs - self.reset_at_secs).max(0.0);
        let hold = self.solid_hold_secs.max(0.0);
        if elapsed < hold {
            return 1.0;
        }
        let interval = self.interval_secs.max(0.05);
        let t = elapsed - hold;
        let cycle = interval * 2.0;
        let phase = t % cycle;
        match self.mode {
            CaretBlinkMode::Solid => 1.0,
            CaretBlinkMode::Hard => {
                if phase < interval {
                    1.0
                } else {
                    0.0
                }
            }
            CaretBlinkMode::Smooth => {
                let fade = self.fade_secs.max(0.001).min(interval * 0.5);
                if phase < fade {
                    // Fade out smoothly from 1.0 -> 0.0
                    let u = (phase / fade) as f32;
                    0.5 * (1.0 + (PI * u).cos())
                } else if phase < interval {
                    0.0
                } else if phase < interval + fade {
                    // Fade in smoothly from 0.0 -> 1.0
                    let u = ((phase - interval) / fade) as f32;
                    0.5 * (1.0 - (PI * u).cos())
                } else {
                    1.0
                }
            }
        }
    }

    /// Returns `true` when the caret has enough opacity to be drawn.
    #[must_use]
    pub fn is_visible(&self, now_secs: f64) -> bool {
        self.opacity(now_secs) > 0.01
    }

    /// Returns the delay in seconds until the event loop should next wake for this caret,
    /// or `None` for [`CaretBlinkMode::Solid`].
    #[must_use]
    pub fn next_wakeup_secs(&self, now_secs: f64) -> Option<f64> {
        if self.mode == CaretBlinkMode::Solid {
            return None;
        }
        let elapsed = (now_secs - self.reset_at_secs).max(0.0);
        let hold = self.solid_hold_secs.max(0.0);
        if elapsed < hold {
            return Some((hold - elapsed).max(0.001));
        }
        let interval = self.interval_secs.max(0.05);
        let t = elapsed - hold;
        let cycle = interval * 2.0;
        let phase = t % cycle;
        match self.mode {
            CaretBlinkMode::Solid => None,
            CaretBlinkMode::Hard => {
                let next = if phase < interval {
                    interval - phase
                } else {
                    cycle - phase
                };
                Some(next.max(0.001))
            }
            CaretBlinkMode::Smooth => {
                let fade = self.fade_secs.max(0.001).min(interval * 0.5);
                if phase < fade || (phase >= interval && phase < interval + fade) {
                    // 30 Hz fade cadence looks identical on a 2px caret while halving idle wakeups.
                    Some(0.033)
                } else if phase < interval {
                    Some((interval - phase).max(0.001))
                } else {
                    Some((cycle - phase).max(0.001))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_mode_steps_cleanly_between_one_and_zero() {
        let mut s = CaretBlinkState::new(CaretBlinkMode::Hard);
        s.interval_secs = 0.5;
        s.solid_hold_secs = 0.2;
        s.reset(1.0);
        assert_eq!(s.opacity(1.1), 1.0);
        assert!((s.next_wakeup_secs(1.1).unwrap() - 0.1).abs() < 1e-4);
        assert_eq!(s.opacity(1.3), 1.0);
        assert_eq!(s.opacity(1.75), 0.0);
        assert!(!s.is_visible(1.75));
    }

    #[test]
    fn smooth_mode_fades_out_and_in_and_sleeps_on_plateaus() {
        let mut s = CaretBlinkState::new(CaretBlinkMode::Smooth);
        s.interval_secs = 0.5;
        s.fade_secs = 0.2;
        s.solid_hold_secs = 0.4;
        s.reset(0.0);
        assert_eq!(s.opacity(0.2), 1.0);
        assert!((s.next_wakeup_secs(0.2).unwrap() - 0.2).abs() < 1e-4);
        // Mid fade-out (phase = 0.1 of 0.2)
        let mid_out = s.opacity(0.5);
        assert!((mid_out - 0.5).abs() < 1e-3, "got {mid_out}");
        assert_eq!(s.next_wakeup_secs(0.5), Some(0.033));
        // Off plateau (phase = 0.35 of 0.5)
        assert_eq!(s.opacity(0.75), 0.0);
        assert!((s.next_wakeup_secs(0.75).unwrap() - 0.15).abs() < 1e-4);
        // Mid fade-in (phase = 0.6 of 0.5..0.7)
        let mid_in = s.opacity(1.0);
        assert!((mid_in - 0.5).abs() < 1e-3, "got {mid_in}");
        assert_eq!(s.next_wakeup_secs(1.0), Some(0.033));
        // Solid plateau (phase = 0.85)
        assert_eq!(s.opacity(1.25), 1.0);
        assert!((s.next_wakeup_secs(1.25).unwrap() - 0.15).abs() < 1e-4);
    }

    #[test]
    fn solid_mode_never_blinks_or_wakes() {
        let s = CaretBlinkState::new(CaretBlinkMode::Solid);
        assert_eq!(s.opacity(99.0), 1.0);
        assert_eq!(s.next_wakeup_secs(99.0), None);
    }
}
