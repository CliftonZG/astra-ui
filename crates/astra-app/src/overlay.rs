#![forbid(unsafe_code)]

//! Transparent, always-on-top, click-through overlay window configuration for gaming HUDs.

use winit::window::{Window, WindowAttributes, WindowLevel};

/// Configuration for an OS-level overlay window (e.g., an in-game FPS/telemetry HUD).
///
/// Use [`OverlayWindowConfig::gaming_hud`] for a ready-to-use borderless, transparent,
/// click-through, always-on-top preset, or customize individual flags via the builder methods.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayWindowConfig {
    /// Keep the overlay window pinned above normal desktop and borderless-fullscreen windows.
    pub always_on_top: bool,
    /// Enable alpha-composited transparent window backing store.
    pub transparent: bool,
    /// Ignore pointer hit-testing so mouse input passes through to the underlying game/app.
    pub click_through: bool,
    /// Show OS window titlebar and borders (`false` for HUD overlays).
    pub decorations: bool,
    /// Master HUD opacity in `0.0..=1.0`.
    pub hud_opacity: f32,
}

impl Default for OverlayWindowConfig {
    fn default() -> Self {
        Self::new()
    }
}

impl OverlayWindowConfig {
    /// Creates a standard non-overlay window configuration.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            always_on_top: false,
            transparent: false,
            click_through: false,
            decorations: true,
            hud_opacity: 1.0,
        }
    }

    /// Preset tuned for a borderless, transparent, click-through, always-on-top gaming HUD.
    #[must_use]
    pub const fn gaming_hud() -> Self {
        Self {
            always_on_top: true,
            transparent: true,
            click_through: true,
            decorations: false,
            hud_opacity: 0.92,
        }
    }

    /// Sets whether the window floats above normal windows.
    #[must_use]
    pub const fn always_on_top(mut self, enabled: bool) -> Self {
        self.always_on_top = enabled;
        self
    }

    /// Sets whether the window requests a transparent alpha-composited surface.
    #[must_use]
    pub const fn transparent(mut self, enabled: bool) -> Self {
        self.transparent = enabled;
        self
    }

    /// Sets whether pointer events pass through the window to underlying applications.
    #[must_use]
    pub const fn click_through(mut self, enabled: bool) -> Self {
        self.click_through = enabled;
        self
    }

    /// Sets whether OS window decorations (titlebar/frame) are visible.
    #[must_use]
    pub const fn decorations(mut self, enabled: bool) -> Self {
        self.decorations = enabled;
        self
    }

    /// Sets the master HUD opacity, clamped to `0.0..=1.0` (non-finite values default to `1.0`).
    #[must_use]
    pub fn hud_opacity(mut self, opacity: f32) -> Self {
        self.hud_opacity = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        self
    }

    /// Returns the recommended clear-color alpha (`0.0` for transparent overlays, otherwise `hud_opacity`).
    #[must_use]
    pub fn clear_alpha(&self) -> f64 {
        if self.transparent {
            0.0
        } else {
            f64::from(self.hud_opacity.clamp(0.0, 1.0))
        }
    }

    /// Applies creation-time overlay flags to a `winit` [`WindowAttributes`] builder.
    #[must_use]
    pub fn apply_to_window_attributes(&self, attrs: WindowAttributes) -> WindowAttributes {
        let level = if self.always_on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        attrs
            .with_transparent(self.transparent)
            .with_decorations(self.decorations)
            .with_window_level(level)
    }

    /// Applies runtime overlay flags (window level, decorations, click-through hit-testing)
    /// to an already-created `winit` [`Window`].
    pub fn apply_to_window(&self, window: &Window) {
        let level = if self.always_on_top {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        window.set_window_level(level);
        window.set_decorations(self.decorations);
        let _ = window.set_cursor_hittest(!self.click_through);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_standard_window() {
        let cfg = OverlayWindowConfig::default();
        assert!(!cfg.always_on_top);
        assert!(!cfg.transparent);
        assert!(!cfg.click_through);
        assert!(cfg.decorations);
        assert!((cfg.hud_opacity - 1.0).abs() < f32::EPSILON);
        assert!((cfg.clear_alpha() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn gaming_hud_preset_enables_overlay_flags() {
        let cfg = OverlayWindowConfig::gaming_hud();
        assert!(cfg.always_on_top);
        assert!(cfg.transparent);
        assert!(cfg.click_through);
        assert!(!cfg.decorations);
        assert!(cfg.hud_opacity > 0.0 && cfg.hud_opacity <= 1.0);
        assert_eq!(cfg.clear_alpha(), 0.0);
    }

    #[test]
    fn builder_chain_overrides_and_clamps_opacity() {
        let cfg = OverlayWindowConfig::new()
            .always_on_top(true)
            .transparent(true)
            .click_through(false)
            .decorations(false)
            .hud_opacity(1.5);
        assert!(cfg.always_on_top);
        assert!(cfg.transparent);
        assert!(!cfg.click_through);
        assert!(!cfg.decorations);
        assert_eq!(cfg.hud_opacity, 1.0);

        let clamped_low = cfg.hud_opacity(-0.25);
        assert_eq!(clamped_low.hud_opacity, 0.0);

        let nan_safe = cfg.hud_opacity(f32::NAN);
        assert_eq!(nan_safe.hud_opacity, 1.0);
    }

    #[test]
    fn clear_alpha_uses_hud_opacity_when_opaque() {
        let cfg = OverlayWindowConfig::new()
            .transparent(false)
            .hud_opacity(0.75);
        assert!((cfg.clear_alpha() - 0.75).abs() < 1e-6);
    }
}
