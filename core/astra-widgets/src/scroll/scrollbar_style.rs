//! Customizable overlay scrollbar visibility, insets, thickness, rounding, and state colors.

use crate::scroll_2d::ScrollState2D;
use serde::{Deserialize, Serialize};

/// Controls when an overlay scrollbar is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ScrollbarVisibility {
    /// Always visible whenever content exceeds the viewport.
    #[default]
    Always,
    /// Hidden while idle; appears when scrolling or when hovered/dragged.
    WhenScrolling,
    /// Never drawn (scroll gestures still work).
    Never,
}

/// Visual and inset customization options for overlay scrollbars.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScrollbarStyle {
    /// When the scrollbar should be displayed.
    #[serde(default)]
    pub visibility: ScrollbarVisibility,
    /// Distance from the top edge (or left/start edge for horizontal bars) in logical pixels.
    pub inset_top: f32,
    /// Distance from the bottom edge of the viewport in logical pixels.
    pub inset_bottom: f32,
    /// Distance from the right (end) edge of the viewport in logical pixels.
    pub inset_right: f32,
    /// Idle thickness (width for vertical bars, height for horizontal bars) in logical pixels.
    pub width: f32,
    /// Expanded thickness when hovered with the pointer.
    #[serde(default = "default_hover_width")]
    pub hover_width: f32,
    /// Expanded thickness when actively dragged/touched.
    #[serde(default = "default_active_width")]
    pub active_width: f32,
    /// Seconds to stay visible after the last scroll event in [`ScrollbarVisibility::WhenScrolling`] mode.
    #[serde(default = "default_fade_delay")]
    pub fade_delay_secs: f32,
    /// Corner rounding radius in logical pixels.
    pub corner_radius: f32,
    /// Minimum thumb length so long documents stay grabbable.
    pub min_thumb_len: f32,
    /// Idle thumb RGBA color (`0.0..=1.0`).
    pub color: [f32; 4],
    /// Thumb RGBA color while hovered (`0.0..=1.0`).
    pub hover_color: [f32; 4],
    /// Thumb RGBA color while actively dragged (`0.0..=1.0`).
    pub active_color: [f32; 4],
}

const SCROLLBAR_FADE_OUT_SECS: f32 = 0.25;

const fn default_hover_width() -> f32 {
    10.0
}

const fn default_active_width() -> f32 {
    12.0
}

const fn default_fade_delay() -> f32 {
    1.2
}

impl Default for ScrollbarStyle {
    fn default() -> Self {
        Self {
            visibility: ScrollbarVisibility::Always,
            inset_top: 4.0,
            inset_bottom: 4.0,
            inset_right: 3.0,
            width: 5.0,
            hover_width: default_hover_width(),
            active_width: default_active_width(),
            fade_delay_secs: default_fade_delay(),
            corner_radius: 2.5,
            min_thumb_len: 24.0,
            color: [0.60, 0.64, 0.72, 0.38],
            hover_color: [0.72, 0.76, 0.84, 0.62],
            active_color: [0.35, 0.58, 0.98, 0.88],
        }
    }
}

impl ScrollbarStyle {
    /// macOS overlay scrollbar preset matching AppKit / Flutter `CupertinoScrollbar` defaults
    /// (`WhenScrolling` auto-fade, `6pt` resting width expanding to `9pt` on hover).
    #[must_use]
    pub const fn macos() -> Self {
        Self {
            visibility: ScrollbarVisibility::WhenScrolling,
            inset_top: 4.0,
            inset_bottom: 4.0,
            inset_right: 3.0,
            width: 6.0,
            hover_width: 9.0,
            active_width: 10.0,
            fade_delay_secs: 1.0,
            corner_radius: 3.0,
            min_thumb_len: 28.0,
            color: [0.58, 0.62, 0.70, 0.42],
            hover_color: [0.72, 0.76, 0.84, 0.68],
            active_color: [0.35, 0.58, 0.98, 0.88],
        }
    }

    /// Returns the active thumb RGBA color for the given interaction state.
    #[must_use]
    pub const fn color_for(&self, hovered: bool, active: bool) -> [f32; 4] {
        if active {
            self.active_color
        } else if hovered {
            self.hover_color
        } else {
            self.color
        }
    }

    /// Returns the scrollbar opacity factor (`0.0..=1.0`) for the given activity timestamp and state.
    #[must_use]
    pub fn opacity_factor(
        &self,
        last_activity_secs: Option<f64>,
        now_secs: f64,
        hovered: bool,
        active: bool,
    ) -> f32 {
        match self.visibility {
            ScrollbarVisibility::Never => 0.0,
            ScrollbarVisibility::Always => 1.0,
            ScrollbarVisibility::WhenScrolling => {
                if hovered || active {
                    return 1.0;
                }
                let Some(last) = last_activity_secs else {
                    return 0.0;
                };
                let elapsed = (now_secs - last).max(0.0) as f32;
                let delay = self.fade_delay_secs.max(0.0);
                if elapsed <= delay {
                    1.0
                } else if elapsed < delay + SCROLLBAR_FADE_OUT_SECS {
                    (1.0 - (elapsed - delay) / SCROLLBAR_FADE_OUT_SECS).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            }
        }
    }

    /// Returns `true` when the scrollbar is currently visible enough to draw and hit-test.
    #[must_use]
    pub fn is_visible_at(
        &self,
        last_activity_secs: Option<f64>,
        now_secs: f64,
        hovered: bool,
        active: bool,
    ) -> bool {
        self.opacity_factor(last_activity_secs, now_secs, hovered, active) > 0.004
    }

    /// Returns the faded RGBA color for the scrollbar at `now_secs`, or `None` when hidden.
    #[must_use]
    pub fn color_for_at(
        &self,
        last_activity_secs: Option<f64>,
        now_secs: f64,
        hovered: bool,
        active: bool,
    ) -> Option<[f32; 4]> {
        let factor = self.opacity_factor(last_activity_secs, now_secs, hovered, active);
        if factor <= 0.004 {
            return None;
        }
        let [r, g, b, a] = self.color_for(hovered, active);
        Some([r, g, b, a * factor])
    }

    /// Returns the delay (in seconds) until the event loop should next wake for auto-hide fading.
    #[must_use]
    pub fn next_wakeup_secs(
        &self,
        last_activity_secs: Option<f64>,
        now_secs: f64,
        hovered: bool,
        active: bool,
    ) -> Option<f64> {
        if self.visibility != ScrollbarVisibility::WhenScrolling || hovered || active {
            return None;
        }
        let last = last_activity_secs?;
        let elapsed = (now_secs - last).max(0.0);
        let delay = f64::from(self.fade_delay_secs.max(0.0));
        let end = delay + f64::from(SCROLLBAR_FADE_OUT_SECS);
        if elapsed < delay {
            Some((delay - elapsed).max(0.001))
        } else if elapsed < end {
            Some(0.016)
        } else {
            None
        }
    }

    /// Returns the thumb thickness for the given interaction state (expands inward).
    #[must_use]
    pub const fn width_for(&self, hovered: bool, active: bool) -> f32 {
        if active {
            self.active_width
        } else if hovered {
            self.hover_width
        } else {
            self.width
        }
    }

    /// Returns the corner radius for the given interaction state (keeps pill caps round when expanded).
    #[must_use]
    pub fn radius_for(&self, hovered: bool, active: bool) -> f32 {
        let w = self.width_for(hovered, active).max(1.0);
        if self.corner_radius >= self.width * 0.49 {
            w * 0.5
        } else {
            self.corner_radius.min(w * 0.5)
        }
    }

    /// Computes the `(x, y, width, height)` track rectangle for a vertical scrollbar.
    #[must_use]
    pub fn vertical_track(&self, viewport: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
        self.vertical_track_for(viewport, false, false)
    }

    /// Computes the vertical track rectangle for the given hover/active interaction state,
    /// anchoring on the left edge when `is_rtl` is true or the right edge otherwise.
    #[must_use]
    pub fn vertical_track_aligned(
        &self,
        viewport: (f32, f32, f32, f32),
        hovered: bool,
        active: bool,
        is_rtl: bool,
    ) -> (f32, f32, f32, f32) {
        let (vx, vy, vw, vh) = viewport;
        let top = self.inset_top.max(0.0);
        let bottom = self.inset_bottom.max(0.0);
        let edge = self.inset_right.max(0.0);
        let w = self.width_for(hovered, active).max(1.0);
        let x = if is_rtl {
            vx + edge
        } else {
            vx + vw - edge - w
        };
        (x, vy + top, w, (vh - top - bottom).max(0.0))
    }

    /// Computes the vertical track rectangle for the given hover/active interaction state.
    #[must_use]
    pub fn vertical_track_for(
        &self,
        viewport: (f32, f32, f32, f32),
        hovered: bool,
        active: bool,
    ) -> (f32, f32, f32, f32) {
        self.vertical_track_aligned(viewport, hovered, active, false)
    }

    /// Computes the `(x, y, width, height)` thumb rectangle for a vertical scrollbar,
    /// or `None` when the content fits inside the viewport.
    #[must_use]
    pub fn vertical_thumb_rect(
        &self,
        viewport: (f32, f32, f32, f32),
        state: &ScrollState2D,
        content_h: f32,
    ) -> Option<(f32, f32, f32, f32)> {
        self.vertical_thumb_rect_for(viewport, state, content_h, false, false)
    }

    /// Computes the vertical thumb rectangle for the given hover/active state,
    /// anchoring its right edge at `inset_right` so expansion grows cleanly inward.
    #[must_use]
    pub fn vertical_thumb_rect_for(
        &self,
        viewport: (f32, f32, f32, f32),
        state: &ScrollState2D,
        content_h: f32,
        hovered: bool,
        active: bool,
    ) -> Option<(f32, f32, f32, f32)> {
        self.vertical_thumb_rect_aligned(viewport, state, content_h, hovered, active, false)
    }

    /// Computes the vertical thumb rectangle anchored at the trailing edge for `is_rtl`.
    #[must_use]
    pub fn vertical_thumb_rect_aligned(
        &self,
        viewport: (f32, f32, f32, f32),
        state: &ScrollState2D,
        content_h: f32,
        hovered: bool,
        active: bool,
        is_rtl: bool,
    ) -> Option<(f32, f32, f32, f32)> {
        let (tx, ty, tw, track_len) =
            self.vertical_track_aligned(viewport, hovered, active, is_rtl);
        let m = state.thumb_metrics_y(viewport.3, content_h, track_len, self.min_thumb_len);
        m.visible.then_some((tx, ty + m.offset, tw, m.length))
    }

    /// Computes the `(x, y, width, height)` track rectangle for a horizontal scrollbar.
    #[must_use]
    pub fn horizontal_track(&self, viewport: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
        self.horizontal_track_for(viewport, false, false)
    }

    /// Computes the horizontal track rectangle for the given hover/active interaction state,
    /// anchoring its bottom edge at `inset_bottom` so expansion grows cleanly upward.
    #[must_use]
    pub fn horizontal_track_for(
        &self,
        viewport: (f32, f32, f32, f32),
        hovered: bool,
        active: bool,
    ) -> (f32, f32, f32, f32) {
        let (vx, vy, vw, vh) = viewport;
        let start = self.inset_top.max(0.0);
        let end = self.inset_right.max(0.0);
        let bottom = self.inset_bottom.max(0.0);
        let h = self.width_for(hovered, active).max(1.0);
        (
            vx + start,
            vy + vh - bottom - h,
            (vw - start - end).max(0.0),
            h,
        )
    }

    /// Computes the `(x, y, width, height)` thumb rectangle for a horizontal scrollbar,
    /// or `None` when the content fits inside the viewport.
    #[must_use]
    pub fn horizontal_thumb_rect(
        &self,
        viewport: (f32, f32, f32, f32),
        state: &ScrollState2D,
        content_w: f32,
    ) -> Option<(f32, f32, f32, f32)> {
        self.horizontal_thumb_rect_for(viewport, state, content_w, false, false)
    }

    /// Computes the horizontal thumb rectangle for the given hover/active state,
    /// anchoring its bottom edge at `inset_bottom` so expansion grows cleanly upward.
    #[must_use]
    pub fn horizontal_thumb_rect_for(
        &self,
        viewport: (f32, f32, f32, f32),
        state: &ScrollState2D,
        content_w: f32,
        hovered: bool,
        active: bool,
    ) -> Option<(f32, f32, f32, f32)> {
        let (tx, ty, track_len, th) = self.horizontal_track_for(viewport, hovered, active);
        let m = state.thumb_metrics_x(viewport.2, content_w, track_len, self.min_thumb_len);
        m.visible.then_some((tx + m.offset, ty, m.length, th))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrollbar_style_applies_insets_width_and_state_colors() {
        let style = ScrollbarStyle {
            inset_top: 10.0,
            inset_bottom: 12.0,
            inset_right: 6.0,
            width: 8.0,
            corner_radius: 4.0,
            ..ScrollbarStyle::default()
        };
        let mut s = ScrollState2D::new();
        s.scroll_by(0.0, 200.0, (400.0, 200.0), (400.0, 1000.0));
        let (tx, ty, tw, tl) = style.vertical_track((0.0, 0.0, 400.0, 200.0));
        assert_eq!((tx, ty, tw, tl), (386.0, 10.0, 8.0, 178.0));
        let (rx, ry, rw, rh) = style
            .vertical_thumb_rect((0.0, 0.0, 400.0, 200.0), &s, 1000.0)
            .unwrap();
        assert_eq!((rx, rw), (386.0, 8.0));
        assert!(ry >= 10.0 && ry + rh <= 188.01);
        assert_eq!(style.color_for(false, false), style.color);
        assert_eq!(style.color_for(true, false), style.hover_color);
        assert_eq!(style.color_for(true, true), style.active_color);
        // Hover/active expansion grows inward while keeping the right edge anchored.
        let (hx, _, hw, _) = style
            .vertical_thumb_rect_for((0.0, 0.0, 400.0, 200.0), &s, 1000.0, true, false)
            .unwrap();
        assert_eq!(hx + hw, 400.0 - 6.0);
        assert_eq!(hw, style.hover_width);
        let (ax, _, aw, _) = style
            .vertical_thumb_rect_for((0.0, 0.0, 400.0, 200.0), &s, 1000.0, true, true)
            .unwrap();
        assert_eq!(ax + aw, 400.0 - 6.0);
        assert_eq!(aw, style.active_width);
    }

    #[test]
    fn horizontal_track_and_thumb_expand_upward_from_bottom_inset() {
        let style = ScrollbarStyle {
            inset_top: 8.0,
            inset_bottom: 5.0,
            inset_right: 14.0,
            width: 6.0,
            hover_width: 10.0,
            active_width: 12.0,
            corner_radius: 3.0,
            ..ScrollbarStyle::default()
        };
        let vp = (10.0, 20.0, 400.0, 200.0);
        let (tx, ty, tl, th) = style.horizontal_track(vp);
        assert_eq!((tx, ty, tl, th), (18.0, 209.0, 378.0, 6.0));
        let mut s = ScrollState2D::new();
        assert!(style.horizontal_thumb_rect(vp, &s, 300.0).is_none());
        s.scroll_by(150.0, 0.0, (400.0, 200.0), (1200.0, 200.0));
        let (hx, hy, _, hh) = style
            .horizontal_thumb_rect_for(vp, &s, 1200.0, true, false)
            .unwrap();
        assert_eq!(hy + hh, 220.0 - 5.0);
        assert_eq!(hh, 10.0);
        assert!(hx >= 18.0);
        let (_, ay, _, ah) = style
            .horizontal_thumb_rect_for(vp, &s, 1200.0, true, true)
            .unwrap();
        assert_eq!(ay + ah, 220.0 - 5.0);
        assert_eq!(ah, 12.0);
    }

    #[test]
    fn when_scrolling_visibility_fades_after_delay_and_respects_interaction() {
        let mut style = ScrollbarStyle {
            visibility: ScrollbarVisibility::WhenScrolling,
            fade_delay_secs: 1.0,
            ..ScrollbarStyle::default()
        };
        assert_eq!(style.opacity_factor(None, 5.0, false, false), 0.0);
        assert!(!style.is_visible_at(None, 5.0, false, false));
        assert_eq!(style.next_wakeup_secs(None, 5.0, false, false), None);

        let last = Some(10.0);
        assert_eq!(style.opacity_factor(last, 10.5, false, false), 1.0);
        assert_eq!(style.next_wakeup_secs(last, 10.5, false, false), Some(0.5));
        let mid = style.opacity_factor(last, 11.125, false, false);
        assert!((mid - 0.5).abs() < 1e-3);
        assert_eq!(
            style.next_wakeup_secs(last, 11.125, false, false),
            Some(0.016)
        );
        assert_eq!(style.opacity_factor(last, 11.3, false, false), 0.0);
        assert_eq!(style.color_for_at(last, 11.3, false, false), None);
        assert_eq!(style.next_wakeup_secs(last, 11.3, false, false), None);

        // Hover or active drag keeps scrollbar fully visible with no fade wakeup.
        assert_eq!(style.opacity_factor(last, 20.0, true, false), 1.0);
        assert_eq!(style.next_wakeup_secs(last, 20.0, true, false), None);
        assert_eq!(style.opacity_factor(last, 20.0, false, true), 1.0);
        assert_eq!(style.next_wakeup_secs(last, 20.0, false, true), None);

        style.visibility = ScrollbarVisibility::Always;
        assert_eq!(style.opacity_factor(None, 0.0, false, false), 1.0);
        assert_eq!(style.next_wakeup_secs(last, 10.5, false, false), None);

        style.visibility = ScrollbarVisibility::Never;
        assert_eq!(style.opacity_factor(last, 10.5, true, true), 0.0);
        assert_eq!(style.next_wakeup_secs(last, 10.5, false, false), None);
    }
}
