//! Screen-fatigue pacing monitor for subtle contrast/warmth adaptation and micro-break prompts.

/// Actionable comfort suggestion derived from continuous active session time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ComfortCue {
    /// No adjustment needed.
    Fresh,
    /// Softly warm surface tint and reduce high-contrast glare (`0.0..=1.0`).
    GentleWarmth { strength: f32 },
    /// Suggest a brief 20-second eye rest (20-20-20 rule).
    SuggestMicroBreak { active_minutes: u32 },
}

/// Tracks continuous active interaction time (ignoring idle gaps).
#[derive(Debug, Clone)]
pub struct FatigueGuardian {
    idle_reset_ms: u64,
    warmth_after_ms: u64,
    break_after_ms: u64,
    session_start_ms: Option<u64>,
    last_activity_ms: Option<u64>,
}

impl Default for FatigueGuardian {
    fn default() -> Self {
        Self {
            idle_reset_ms: 5 * 60 * 1_000,
            warmth_after_ms: 15 * 60 * 1_000,
            break_after_ms: 20 * 60 * 1_000,
            session_start_ms: None,
            last_activity_ms: None,
        }
    }
}

impl FatigueGuardian {
    /// Records user interaction at `now_ms` and returns the current [`ComfortCue`].
    pub fn record_activity(&mut self, now_ms: u64) -> ComfortCue {
        if let Some(last) = self.last_activity_ms {
            if now_ms.saturating_sub(last) >= self.idle_reset_ms {
                self.session_start_ms = Some(now_ms);
            }
        } else {
            self.session_start_ms = Some(now_ms);
        }
        self.last_activity_ms = Some(now_ms);
        self.evaluate(now_ms)
    }

    /// Evaluates the current comfort cue at `now_ms` without recording new activity.
    #[must_use]
    pub fn evaluate(&self, now_ms: u64) -> ComfortCue {
        let Some(start) = self.session_start_ms else {
            return ComfortCue::Fresh;
        };
        let elapsed = now_ms.saturating_sub(start);
        if elapsed >= self.break_after_ms {
            ComfortCue::SuggestMicroBreak {
                active_minutes: (elapsed / 60_000) as u32,
            }
        } else if elapsed >= self.warmth_after_ms {
            let span = (self.break_after_ms - self.warmth_after_ms).max(1) as f32;
            let strength = ((elapsed - self.warmth_after_ms) as f32 / span).clamp(0.0, 1.0);
            ComfortCue::GentleWarmth { strength }
        } else {
            ComfortCue::Fresh
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progresses_from_fresh_to_warmth_to_micro_break_and_resets_after_idle() {
        let mut g = FatigueGuardian::default();
        assert_eq!(g.record_activity(0), ComfortCue::Fresh);
        assert_eq!(g.record_activity(4 * 60_000), ComfortCue::Fresh);
        assert_eq!(g.record_activity(8 * 60_000), ComfortCue::Fresh);
        assert_eq!(g.record_activity(12 * 60_000), ComfortCue::Fresh);
        assert!(matches!(
            g.record_activity(16 * 60_000),
            ComfortCue::GentleWarmth { .. }
        ));
        assert!(matches!(
            g.record_activity(19 * 60_000),
            ComfortCue::GentleWarmth { .. }
        ));
        assert!(matches!(
            g.record_activity(21 * 60_000),
            ComfortCue::SuggestMicroBreak { active_minutes: 21 }
        ));
        // After >5 min idle gap, session resets cleanly.
        assert_eq!(g.record_activity(30 * 60_000), ComfortCue::Fresh);
    }
}
