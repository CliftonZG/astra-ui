//! Cross-platform native haptic feedback helper (`NSHapticFeedbackManager` on macOS, no-op elsewhere).

/// Semantic Force Touch / haptic feedback pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HapticPattern {
    /// Crisp light tick for snapping between discrete options (tabs, profiles, presets).
    Alignment,
    /// Distinct notch for binary/mode changes (e.g., Light/Dark toggle).
    LevelChange,
    /// Tactile confirmation tap for primary actions (launch, save, install).
    Generic,
}

#[cfg(target_os = "macos")]
impl HapticPattern {
    const fn ns_pattern(self) -> isize {
        match self {
            Self::Generic => 0,     // NSHapticFeedbackPatternGeneric
            Self::Alignment => 1,   // NSHapticFeedbackPatternAlignment
            Self::LevelChange => 2, // NSHapticFeedbackPatternLevelChange
        }
    }
}

/// Fires a non-blocking native haptic tap on supported hardware (MacBook Force Touch trackpad).
#[cfg(target_os = "macos")]
pub fn trigger_haptic(pattern: HapticPattern) {
    use objc::runtime::{Class, Object};
    use objc::{msg_send, sel, sel_impl};

    // NSHapticFeedbackPerformanceTimeNow = 1
    const PERF_TIME_NOW: usize = 1;
    unsafe {
        if let Some(cls) = Class::get("NSHapticFeedbackManager") {
            let performer: *mut Object = msg_send![cls, defaultPerformer];
            if !performer.is_null() {
                let _: () = msg_send![
                    performer,
                    performFeedbackPattern: pattern.ns_pattern()
                    performanceTime: PERF_TIME_NOW
                ];
            }
        }
    }
}

/// No-op fallback on non-macOS hosts.
#[cfg(not(target_os = "macos"))]
pub fn trigger_haptic(_pattern: HapticPattern) {}
