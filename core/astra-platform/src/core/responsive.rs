//! Cross-platform identity metadata and responsive layout breakpoints.

use serde::{Deserialize, Serialize};

/// Host operating system / runtime family for chrome insets and shortcut labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlatformKind {
    MacOs,
    Windows,
    Linux,
    Android,
    Ios,
    Web,
}

impl PlatformKind {
    /// Returns the compile-time target platform.
    #[must_use]
    pub const fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(target_os = "android")]
        {
            Self::Android
        }
        #[cfg(target_os = "ios")]
        {
            Self::Ios
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self::Web
        }
        #[cfg(not(any(
            target_os = "macos",
            target_os = "windows",
            target_os = "android",
            target_os = "ios",
            target_arch = "wasm32"
        )))]
        {
            Self::Linux
        }
    }

    /// Returns the user-facing primary modifier label (`"⌘"` on Apple platforms, `"Ctrl+"` elsewhere).
    #[must_use]
    pub const fn shortcut_prefix(self) -> &'static str {
        match self {
            Self::MacOs | Self::Ios => "⌘",
            Self::Windows | Self::Linux | Self::Android | Self::Web => "Ctrl+",
        }
    }

    /// Returns the leading toolbar inset in logical points (leaves room for macOS traffic lights).
    #[must_use]
    pub const fn toolbar_leading_inset(self) -> f32 {
        match self {
            Self::MacOs => 78.0,
            Self::Windows | Self::Linux | Self::Android | Self::Ios | Self::Web => 12.0,
        }
    }

    /// Returns `true` when touch is the primary pointer modality.
    #[must_use]
    pub const fn is_touch_primary(self) -> bool {
        matches!(self, Self::Android | Self::Ios)
    }
}

/// Adaptive window-width class shared across desktop, tablet, and phone layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResponsiveBreakpoint {
    Compact,
    Medium,
    Expanded,
}

impl ResponsiveBreakpoint {
    /// Classifies a logical viewport width into Compact (<600), Medium (<960), or Expanded (≥960).
    #[must_use]
    pub fn from_width(width: f32) -> Self {
        if !width.is_finite() || width < 600.0 {
            Self::Compact
        } else if width < 960.0 {
            Self::Medium
        } else {
            Self::Expanded
        }
    }

    /// Returns `true` for phone-class compact widths.
    #[must_use]
    pub const fn is_compact(self) -> bool {
        matches!(self, Self::Compact)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_kind_defaults_are_consistent() {
        assert_eq!(PlatformKind::MacOs.shortcut_prefix(), "⌘");
        assert_eq!(PlatformKind::Ios.shortcut_prefix(), "⌘");
        assert_eq!(PlatformKind::Android.shortcut_prefix(), "Ctrl+");
        assert_eq!(PlatformKind::Windows.shortcut_prefix(), "Ctrl+");
        assert_eq!(PlatformKind::MacOs.toolbar_leading_inset(), 78.0);
        assert_eq!(PlatformKind::Android.toolbar_leading_inset(), 12.0);
        assert!(PlatformKind::Android.is_touch_primary());
        assert!(PlatformKind::Ios.is_touch_primary());
        assert!(!PlatformKind::MacOs.is_touch_primary());
        let _ = PlatformKind::current();
    }

    #[test]
    fn responsive_breakpoints_classify_widths() {
        assert_eq!(
            ResponsiveBreakpoint::from_width(390.0),
            ResponsiveBreakpoint::Compact
        );
        assert!(ResponsiveBreakpoint::from_width(f32::NAN).is_compact());
        assert_eq!(
            ResponsiveBreakpoint::from_width(600.0),
            ResponsiveBreakpoint::Medium
        );
        assert_eq!(
            ResponsiveBreakpoint::from_width(959.9),
            ResponsiveBreakpoint::Medium
        );
        assert_eq!(
            ResponsiveBreakpoint::from_width(960.0),
            ResponsiveBreakpoint::Expanded
        );
        assert!(!ResponsiveBreakpoint::from_width(1440.0).is_compact());
    }
}
