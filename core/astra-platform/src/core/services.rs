//! Platform-adaptive design-language tokens and ergonomics resolved per OS.

use crate::responsive::PlatformKind;
use serde::{Deserialize, Serialize};

/// Native design system family guiding default spacing, radii, and touch targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DesignLanguage {
    Material3,
    Cupertino,
    Fluent,
    Neutral,
}

/// Platform-adaptive ergonomics and visual tokens resolved per OS.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AdaptiveTokens {
    pub design_language: DesignLanguage,
    pub min_touch_target: f32,
    pub corner_radius_small: f32,
    pub corner_radius_medium: f32,
    pub prefers_glass_effects: bool,
}

impl AdaptiveTokens {
    /// Returns idiomatic defaults for the specified [`PlatformKind`].
    #[must_use]
    pub const fn for_platform(platform: PlatformKind) -> Self {
        match platform {
            PlatformKind::Android => Self {
                design_language: DesignLanguage::Material3,
                min_touch_target: 48.0,
                corner_radius_small: 8.0,
                corner_radius_medium: 16.0,
                prefers_glass_effects: false,
            },
            PlatformKind::Ios => Self {
                design_language: DesignLanguage::Cupertino,
                min_touch_target: 44.0,
                corner_radius_small: 8.0,
                corner_radius_medium: 14.0,
                prefers_glass_effects: true,
            },
            PlatformKind::MacOs => Self {
                design_language: DesignLanguage::Cupertino,
                min_touch_target: 28.0,
                corner_radius_small: 6.0,
                corner_radius_medium: 10.0,
                prefers_glass_effects: true,
            },
            PlatformKind::Windows => Self {
                design_language: DesignLanguage::Fluent,
                min_touch_target: 32.0,
                corner_radius_small: 4.0,
                corner_radius_medium: 8.0,
                prefers_glass_effects: true,
            },
            PlatformKind::Linux | PlatformKind::Web => Self {
                design_language: DesignLanguage::Neutral,
                min_touch_target: 32.0,
                corner_radius_small: 6.0,
                corner_radius_medium: 10.0,
                prefers_glass_effects: false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::haptics::{HapticPort, HapticStyle, NoopHapticPort};
    use crate::window::{
        DisplayId, DisplayInfo, MultiWindowRegistry, SafeAreaInsets, SurfaceMetrics, WindowId,
        WindowRecord,
    };

    #[test]
    fn safe_area_defaults_match_mobile_vs_desktop() {
        assert!(!SafeAreaInsets::default_for(PlatformKind::Android).is_empty());
        assert!(!SafeAreaInsets::default_for(PlatformKind::Ios).is_empty());
        assert!(SafeAreaInsets::default_for(PlatformKind::MacOs).is_empty());
        assert!(SafeAreaInsets::default_for(PlatformKind::Linux).is_empty());
    }

    #[test]
    fn multi_window_registry_tracks_displays_focus_and_moves() {
        let mut reg = MultiWindowRegistry::new();
        let d1 = DisplayId(1);
        let d2 = DisplayId(2);
        reg.register_display(DisplayInfo {
            id: d1,
            name: "Built-in".into(),
            width_px: 3024,
            height_px: 1964,
            scale_factor: 2.0,
            refresh_hz: 120.0,
            is_primary: true,
        });
        reg.register_display(DisplayInfo {
            id: d2,
            name: "External".into(),
            width_px: 3840,
            height_px: 2160,
            scale_factor: 2.0,
            refresh_hz: 60.0,
            is_primary: false,
        });
        assert_eq!(reg.displays().count(), 2);

        let metrics = SurfaceMetrics {
            width: 1200.0,
            height: 800.0,
            scale_factor: 2.0,
            safe_area: SafeAreaInsets::default(),
        };
        let w1 = WindowId(1);
        let w2 = WindowId(2);
        reg.register_window(WindowRecord {
            id: w1,
            title: "Main".into(),
            display_id: d1,
            metrics,
            focused: true,
            minimized: false,
            occluded: false,
        });
        reg.register_window(WindowRecord {
            id: w2,
            title: "Inspector".into(),
            display_id: d1,
            metrics,
            focused: true,
            minimized: false,
            occluded: false,
        });
        assert_eq!(reg.active_window().map(|w| w.id), Some(w2));
        assert!(reg.set_focused(w1));
        assert_eq!(reg.active_window().map(|w| w.id), Some(w1));
        assert!(reg.move_window_to_display(w2, d2));
        assert_eq!(reg.windows_on_display(d1).len(), 1);
        assert_eq!(reg.windows_on_display(d2).len(), 1);
        assert!(!reg.move_window_to_display(w2, DisplayId(99)));

        // Per-window minimized / occluded idle tracking.
        assert!(
            reg.is_window_active(w1) && reg.is_window_active(w2) && reg.has_any_active_window()
        );
        assert!(reg.set_minimized(w1, true));
        assert!(!reg.is_window_active(w1));
        assert!(reg.is_window_active(w2));
        assert!(reg.has_any_active_window());
        assert!(reg.set_occluded(w2, true));
        assert!(!reg.is_window_active(w2));
        assert!(!reg.has_any_active_window());
        assert!(reg.set_minimized(w1, false));
        assert!(reg.is_window_active(w1));
        assert!(reg.has_any_active_window());
    }

    #[test]
    fn adaptive_tokens_and_noop_haptics() {
        let android = AdaptiveTokens::for_platform(PlatformKind::Android);
        assert_eq!(android.design_language, DesignLanguage::Material3);
        assert!(android.min_touch_target >= 48.0);
        let mac = AdaptiveTokens::for_platform(PlatformKind::MacOs);
        assert_eq!(mac.design_language, DesignLanguage::Cupertino);
        assert!(mac.prefers_glass_effects);
        let h = NoopHapticPort;
        h.trigger(HapticStyle::Selection);
    }
}
