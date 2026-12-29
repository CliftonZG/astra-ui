//! Accessibility reduced-motion policy adapter for durations and spring animations.

/// OS/user motion comfort preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MotionPolicy {
    #[default]
    Full,
    Reduced,
    None,
}

impl MotionPolicy {
    /// Adapts an animation duration in milliseconds according to the active policy.
    #[must_use]
    pub const fn adapt_duration_ms(self, base_ms: u32) -> u32 {
        match self {
            Self::Full => base_ms,
            Self::Reduced => base_ms / 4,
            Self::None => 0,
        }
    }

    /// Returns whether large spatial/parallax translations should be replaced by gentle fades.
    #[must_use]
    pub const fn prefer_crossfade(self) -> bool {
        !matches!(self, Self::Full)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduced_motion_shortens_and_prefers_crossfade() {
        assert_eq!(MotionPolicy::Full.adapt_duration_ms(240), 240);
        assert!(!MotionPolicy::Full.prefer_crossfade());
        assert_eq!(MotionPolicy::Reduced.adapt_duration_ms(240), 60);
        assert!(MotionPolicy::Reduced.prefer_crossfade());
        assert_eq!(MotionPolicy::None.adapt_duration_ms(240), 0);
    }
}
