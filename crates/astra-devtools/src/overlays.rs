//! Debug overlay toggle flags for rendering and layout diagnostics.

use serde::{Deserialize, Serialize};

/// Individual diagnostic overlay layers that can be toggled at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OverlayKind {
    /// Draws widget layout bounding boxes.
    LayoutBounds,
    /// Highlights layout overflow conditions.
    OverflowWarnings,
    /// Highlights dirty/damaged repaint rectangles.
    DamageRects,
    /// Marks relayout boundary nodes.
    RelayoutBoundaries,
    /// Visualizes glass/backdrop blur halo extents.
    GlassHalos,
}

/// Set of diagnostic overlay toggles exposed by the devtools surface.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DebugOverlays {
    /// Draw widget layout bounds.
    pub show_layout_bounds: bool,
    /// Highlight layout overflow warnings.
    pub show_overflow_warnings: bool,
    /// Highlight damage/dirty rectangles submitted for repaint.
    pub show_damage_rects: bool,
    /// Outline relayout boundaries.
    pub show_relayout_boundaries: bool,
    /// Render glass/backdrop blur halo extents.
    pub show_glass_halos: bool,
}

impl DebugOverlays {
    /// Returns a configuration with every overlay disabled.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            show_layout_bounds: false,
            show_overflow_warnings: false,
            show_damage_rects: false,
            show_relayout_boundaries: false,
            show_glass_halos: false,
        }
    }

    /// Returns a configuration with every overlay enabled.
    #[must_use]
    pub const fn all() -> Self {
        Self {
            show_layout_bounds: true,
            show_overflow_warnings: true,
            show_damage_rects: true,
            show_relayout_boundaries: true,
            show_glass_halos: true,
        }
    }

    /// Returns `true` if the specified overlay is enabled.
    #[must_use]
    pub const fn is_enabled(&self, kind: OverlayKind) -> bool {
        match kind {
            OverlayKind::LayoutBounds => self.show_layout_bounds,
            OverlayKind::OverflowWarnings => self.show_overflow_warnings,
            OverlayKind::DamageRects => self.show_damage_rects,
            OverlayKind::RelayoutBoundaries => self.show_relayout_boundaries,
            OverlayKind::GlassHalos => self.show_glass_halos,
        }
    }

    /// Sets the enabled state for the specified overlay.
    pub fn set(&mut self, kind: OverlayKind, enabled: bool) {
        match kind {
            OverlayKind::LayoutBounds => self.show_layout_bounds = enabled,
            OverlayKind::OverflowWarnings => self.show_overflow_warnings = enabled,
            OverlayKind::DamageRects => self.show_damage_rects = enabled,
            OverlayKind::RelayoutBoundaries => self.show_relayout_boundaries = enabled,
            OverlayKind::GlassHalos => self.show_glass_halos = enabled,
        }
    }

    /// Flips the specified overlay and returns its new state.
    pub fn toggle(&mut self, kind: OverlayKind) -> bool {
        let next = !self.is_enabled(kind);
        self.set(kind, next);
        next
    }

    /// Returns `true` if at least one overlay is enabled.
    #[must_use]
    pub const fn any_enabled(&self) -> bool {
        self.show_layout_bounds
            || self.show_overflow_warnings
            || self.show_damage_rects
            || self.show_relayout_boundaries
            || self.show_glass_halos
    }

    /// Returns the number of enabled overlays.
    #[must_use]
    pub const fn enabled_count(&self) -> usize {
        self.show_layout_bounds as usize
            + self.show_overflow_warnings as usize
            + self.show_damage_rects as usize
            + self.show_relayout_boundaries as usize
            + self.show_glass_halos as usize
    }

    /// Returns all currently enabled overlay kinds.
    #[must_use]
    pub fn enabled_kinds(&self) -> Vec<OverlayKind> {
        const ALL: [OverlayKind; 5] = [
            OverlayKind::LayoutBounds,
            OverlayKind::OverflowWarnings,
            OverlayKind::DamageRects,
            OverlayKind::RelayoutBoundaries,
            OverlayKind::GlassHalos,
        ];
        ALL.into_iter().filter(|&k| self.is_enabled(k)).collect()
    }

    /// Disables all overlays.
    pub fn clear(&mut self) {
        *self = Self::none();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_none_and_all_presets() {
        let none = DebugOverlays::default();
        assert!(!none.any_enabled());
        assert_eq!(none.enabled_count(), 0);
        assert!(none.enabled_kinds().is_empty());

        let all = DebugOverlays::all();
        assert!(all.any_enabled());
        assert_eq!(all.enabled_count(), 5);
        assert_eq!(all.enabled_kinds().len(), 5);
    }

    #[test]
    fn toggle_set_and_clear() {
        let mut overlays = DebugOverlays::none();
        assert!(overlays.toggle(OverlayKind::LayoutBounds));
        assert!(overlays.show_layout_bounds);
        assert!(overlays.toggle(OverlayKind::DamageRects));
        assert!(overlays.show_damage_rects);
        overlays.set(OverlayKind::GlassHalos, true);
        assert!(overlays.show_glass_halos);
        assert_eq!(overlays.enabled_count(), 3);
        assert!(!overlays.toggle(OverlayKind::DamageRects));
        assert_eq!(overlays.enabled_count(), 2);

        overlays.clear();
        assert!(!overlays.any_enabled());
    }

    #[test]
    fn serde_roundtrip() {
        let overlays = DebugOverlays {
            show_layout_bounds: true,
            show_overflow_warnings: false,
            show_damage_rects: true,
            show_relayout_boundaries: false,
            show_glass_halos: true,
        };
        let json = serde_json::to_string(&overlays).expect("serialize overlays");
        let decoded: DebugOverlays = serde_json::from_str(&json).expect("deserialize overlays");
        assert_eq!(overlays, decoded);
    }
}
