//! Viewport-clamped overlay positioning and zero-idle-wakeup hover tooltip state machine.

use crate::overlays::OverlayPlacement;
use serde::{Deserialize, Serialize};

/// Lightweight logical-pixel rectangle used for overlay anchoring and viewport clamping.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct OverlayRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl OverlayRect {
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[must_use]
    pub fn right(self) -> f32 {
        self.x + self.width
    }

    #[must_use]
    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    #[must_use]
    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }
}

impl OverlayPlacement {
    /// Returns the placement on the opposite side of the anchor widget.
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    /// Computes an overlay rectangle relative to `anchor`, flipping to the opposite side if the
    /// preferred side overflows `viewport` and clamping inside `[margin, viewport - margin]`.
    #[must_use]
    pub fn resolve(
        self,
        anchor: OverlayRect,
        overlay_size: (f32, f32),
        viewport: OverlayRect,
        gap: f32,
        margin: f32,
    ) -> OverlayRect {
        let w = overlay_size.0.max(0.0);
        let h = overlay_size.1.max(0.0);
        let cand = |side: Self| candidate_rect(side, anchor, w, h, gap);
        let chosen = if overflows(cand(self), side_axis(self), viewport, margin) {
            let opp = self.opposite();
            let space_primary = available_space(self, anchor, viewport, gap, margin);
            let space_opp = available_space(opp, anchor, viewport, gap, margin);
            if space_opp > space_primary || !overflows(cand(opp), side_axis(opp), viewport, margin)
            {
                cand(opp)
            } else {
                cand(self)
            }
        } else {
            cand(self)
        };

        let min_x = viewport.x + margin;
        let max_x = (viewport.right() - margin - w).max(min_x);
        let min_y = viewport.y + margin;
        let max_y = (viewport.bottom() - margin - h).max(min_y);
        OverlayRect::new(
            chosen.x.clamp(min_x, max_x),
            chosen.y.clamp(min_y, max_y),
            w,
            h,
        )
    }
}

#[derive(Clone, Copy)]
enum Axis {
    Horizontal,
    Vertical,
}

const fn side_axis(side: OverlayPlacement) -> Axis {
    match side {
        OverlayPlacement::Top | OverlayPlacement::Bottom => Axis::Vertical,
        OverlayPlacement::Left | OverlayPlacement::Right => Axis::Horizontal,
    }
}

fn candidate_rect(
    side: OverlayPlacement,
    anchor: OverlayRect,
    w: f32,
    h: f32,
    gap: f32,
) -> OverlayRect {
    let cx = anchor.x + (anchor.width - w) * 0.5;
    let cy = anchor.y + (anchor.height - h) * 0.5;
    match side {
        OverlayPlacement::Top => OverlayRect::new(cx, anchor.y - gap - h, w, h),
        OverlayPlacement::Bottom => OverlayRect::new(cx, anchor.bottom() + gap, w, h),
        OverlayPlacement::Left => OverlayRect::new(anchor.x - gap - w, cy, w, h),
        OverlayPlacement::Right => OverlayRect::new(anchor.right() + gap, cy, w, h),
    }
}

fn overflows(r: OverlayRect, axis: Axis, vp: OverlayRect, margin: f32) -> bool {
    match axis {
        Axis::Vertical => r.y < vp.y + margin || r.bottom() > vp.bottom() - margin,
        Axis::Horizontal => r.x < vp.x + margin || r.right() > vp.right() - margin,
    }
}

fn available_space(
    side: OverlayPlacement,
    anchor: OverlayRect,
    vp: OverlayRect,
    gap: f32,
    margin: f32,
) -> f32 {
    match side {
        OverlayPlacement::Top => anchor.y - (vp.y + margin) - gap,
        OverlayPlacement::Bottom => (vp.bottom() - margin) - anchor.bottom() - gap,
        OverlayPlacement::Left => anchor.x - (vp.x + margin) - gap,
        OverlayPlacement::Right => (vp.right() - margin) - anchor.right() - gap,
    }
}

/// Hover-delay state machine for tooltips with zero idle wakeups.
#[derive(Debug, Clone, PartialEq)]
pub struct TooltipState {
    pub delay_secs: f64,
    hovered_id: Option<String>,
    anchor: OverlayRect,
    text: String,
    hover_started_secs: f64,
    visible: bool,
}

impl Default for TooltipState {
    fn default() -> Self {
        Self::new(0.45)
    }
}

impl TooltipState {
    /// Creates a new tooltip state machine with the specified hover delay in seconds.
    #[must_use]
    pub fn new(delay_secs: f64) -> Self {
        Self {
            delay_secs: delay_secs.max(0.0),
            hovered_id: None,
            anchor: OverlayRect::default(),
            text: String::new(),
            hover_started_secs: 0.0,
            visible: false,
        }
    }

    /// Arms or updates the currently hovered widget. Moving within the same `id` keeps the timer.
    pub fn on_hover(
        &mut self,
        id: impl Into<String>,
        anchor: OverlayRect,
        text: impl Into<String>,
        now_secs: f64,
    ) {
        let id_str = id.into();
        if self.hovered_id.as_deref() == Some(id_str.as_str()) {
            self.anchor = anchor;
            self.text = text.into();
            return;
        }
        self.hovered_id = Some(id_str);
        self.anchor = anchor;
        self.text = text.into();
        self.hover_started_secs = now_secs;
        self.visible = false;
    }

    /// Clears hover state and hides any visible tooltip immediately.
    pub fn on_leave(&mut self) {
        self.hovered_id = None;
        self.text.clear();
        self.visible = false;
    }

    /// Advances the delay timer and returns the visible tooltip text and anchor when ready.
    pub fn tick(&mut self, now_secs: f64) -> Option<(&str, OverlayRect)> {
        self.hovered_id.as_ref()?;
        if !self.visible && (now_secs - self.hover_started_secs) >= self.delay_secs {
            self.visible = true;
        }
        if self.visible {
            Some((self.text.as_str(), self.anchor))
        } else {
            None
        }
    }

    /// Returns seconds until the tooltip should appear, or `None` when idle or already visible.
    #[must_use]
    pub fn next_wakeup_secs(&self, now_secs: f64) -> Option<f64> {
        if self.hovered_id.is_some() && !self.visible {
            Some((self.delay_secs - (now_secs - self.hover_started_secs)).max(0.0))
        } else {
            None
        }
    }

    /// Returns `true` if a tooltip is currently visible.
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.visible
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_placement_flips_on_overflow_and_clamps_to_viewport() {
        let vp = OverlayRect::new(0.0, 0.0, 400.0, 300.0);

        // Near bottom edge: Bottom flips to Top.
        let bottom_anchor = OverlayRect::new(180.0, 260.0, 40.0, 24.0);
        let r = OverlayPlacement::Bottom.resolve(bottom_anchor, (100.0, 40.0), vp, 6.0, 8.0);
        assert_eq!(r.y, 260.0 - 6.0 - 40.0);

        // Near top edge: Top flips to Bottom.
        let top_anchor = OverlayRect::new(180.0, 12.0, 40.0, 24.0);
        let r = OverlayPlacement::Top.resolve(top_anchor, (100.0, 40.0), vp, 6.0, 8.0);
        assert_eq!(r.y, 36.0 + 6.0);

        // Near right edge: Right flips to Left.
        let right_anchor = OverlayRect::new(350.0, 120.0, 40.0, 24.0);
        let r = OverlayPlacement::Right.resolve(right_anchor, (80.0, 30.0), vp, 6.0, 8.0);
        assert_eq!(r.x, 350.0 - 6.0 - 80.0);

        // Near left edge: Left flips to Right.
        let left_anchor = OverlayRect::new(10.0, 120.0, 40.0, 24.0);
        let r = OverlayPlacement::Left.resolve(left_anchor, (80.0, 30.0), vp, 6.0, 8.0);
        assert_eq!(r.x, 50.0 + 6.0);

        // Cross-axis clamping keeps overlay inside viewport margin.
        let corner_anchor = OverlayRect::new(0.0, 20.0, 10.0, 20.0);
        let r = OverlayPlacement::Bottom.resolve(corner_anchor, (120.0, 30.0), vp, 4.0, 8.0);
        assert_eq!(r.x, 8.0);
        assert!(r.right() <= vp.right() - 8.0);
    }

    #[test]
    fn tooltip_state_delays_preserves_timer_and_cancels_cleanly() {
        let mut tip = TooltipState::new(0.5);
        assert_eq!(tip.next_wakeup_secs(1.0), None);
        assert_eq!(tip.tick(1.0), None);

        let a1 = OverlayRect::new(10.0, 10.0, 20.0, 20.0);
        tip.on_hover("save", a1, "Save file", 1.0);
        assert!((tip.next_wakeup_secs(1.2).unwrap() - 0.3).abs() < 1e-6);
        assert_eq!(tip.tick(1.2), None);

        // Re-hovering the same id must not reset hover_started_secs.
        let a2 = OverlayRect::new(12.0, 10.0, 20.0, 20.0);
        tip.on_hover("save", a2, "Save document", 1.4);
        assert!((tip.next_wakeup_secs(1.4).unwrap() - 0.1).abs() < 1e-6);

        let (text, rect) = tip.tick(1.5).expect("tooltip should become visible");
        assert_eq!(text, "Save document");
        assert_eq!(rect, a2);
        assert!(tip.is_visible());
        assert_eq!(tip.next_wakeup_secs(1.6), None);

        tip.on_leave();
        assert!(!tip.is_visible());
        assert_eq!(tip.next_wakeup_secs(2.0), None);
        assert_eq!(tip.tick(2.0), None);
    }
}
