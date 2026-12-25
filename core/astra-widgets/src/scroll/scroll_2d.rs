//! Universal 2D scroll state with proportional thumb metrics, thumb-drag mapping, and momentum.

use crate::ide_controls::ScrollThumbMetrics;
pub use crate::scrollbar_style::{ScrollbarStyle, ScrollbarVisibility};
use serde::{Deserialize, Serialize};

/// Dominant scroll axis locked for the duration of a single trackpad/touch gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScrollAxis {
    Horizontal,
    Vertical,
}

/// Phase of a scroll gesture (mirrors platform wheel/touch phases).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollPhase {
    Started,
    Moved,
    Ended,
    Cancelled,
}

/// Clamped 2D scroll offset and momentum velocity for scrollable lists, tables, canvases, and docs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ScrollState2D {
    pub offset_x: f32,
    pub offset_y: f32,
    pub velocity_x: f32,
    pub velocity_y: f32,
    #[serde(skip)]
    locked_axis: Option<ScrollAxis>,
    #[serde(skip)]
    last_activity_secs: Option<f64>,
    /// Content size measured from the laid-out children, `(width, height)`. Clamping and thumb
    /// metrics use the larger of this and the caller's declared content size, so a scroll view
    /// whose declared extent is an estimate (or `0.0`) still reaches its last child.
    #[serde(skip)]
    measured_content: (f32, f32),
}

impl ScrollState2D {
    /// Creates a zeroed 2D scroll state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            offset_x: 0.0,
            offset_y: 0.0,
            velocity_x: 0.0,
            velocity_y: 0.0,
            locked_axis: None,
            last_activity_secs: None,
            measured_content: (0.0, 0.0),
        }
    }

    /// Records the content size the layout produced this frame (see `measured_content`).
    pub fn set_measured_content(&mut self, width: f32, height: f32) {
        let finite = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        self.measured_content = (finite(width), finite(height));
    }

    /// The content size measured from layout, `(0.0, 0.0)` before the first layout.
    #[must_use]
    pub const fn measured_content(&self) -> (f32, f32) {
        self.measured_content
    }

    /// `content` widened to the measured content size.
    #[must_use]
    pub fn effective_content(&self, content: (f32, f32)) -> (f32, f32) {
        (
            content.0.max(self.measured_content.0),
            content.1.max(self.measured_content.1),
        )
    }

    /// Records the timestamp (in monotonic seconds) of the latest scroll activity.
    pub fn mark_activity(&mut self, now_secs: f64) {
        if now_secs.is_finite() {
            self.last_activity_secs = Some(now_secs);
        }
    }

    /// Returns the timestamp (in monotonic seconds) of the latest scroll activity, if any.
    #[must_use]
    pub const fn last_activity_secs(&self) -> Option<f64> {
        self.last_activity_secs
    }

    /// Clears any axis lock at the start of a new scroll gesture.
    pub fn begin_gesture(&mut self) {
        self.locked_axis = None;
    }

    /// Clears any axis lock when a scroll gesture ends or is cancelled.
    pub fn end_gesture(&mut self) {
        self.locked_axis = None;
    }

    /// Returns the axis currently locked for the active gesture, if any.
    #[must_use]
    pub fn locked_axis(&self) -> Option<ScrollAxis> {
        self.locked_axis
    }

    /// Applies a scroll delta with per-gesture axis locking so slow diagonal trackpad jitter
    /// never snaps back in the opposite direction.
    ///
    /// Returns the actual offset change applied along `primary` (`0.0` when clamped at an edge).
    pub fn scroll_axis_locked(
        &mut self,
        dx: f32,
        dy: f32,
        primary: ScrollAxis,
        viewport: (f32, f32),
        content: (f32, f32),
    ) -> f32 {
        let axis = match self.locked_axis {
            Some(locked) => locked,
            None if dx.abs() > 0.1 || dy.abs() > 0.1 => {
                let chosen = if dx.abs() >= dy.abs() {
                    ScrollAxis::Horizontal
                } else {
                    ScrollAxis::Vertical
                };
                self.locked_axis = Some(chosen);
                chosen
            }
            None => primary,
        };
        let delta = match axis {
            ScrollAxis::Horizontal => dx,
            ScrollAxis::Vertical => dy,
        };
        let (prev, next) = match primary {
            ScrollAxis::Horizontal => {
                let prev = self.offset_x;
                self.scroll_by(delta, 0.0, viewport, content);
                (prev, self.offset_x)
            }
            ScrollAxis::Vertical => {
                let prev = self.offset_y;
                self.scroll_by(0.0, delta, viewport, content);
                (prev, self.offset_y)
            }
        };
        next - prev
    }

    /// Locks the dominant axis per gesture and applies `(dx, dy)` to the matching 2D offset.
    ///
    /// Returns the actual `(applied_dx, applied_dy)` after clamping to `[0, max_scroll]`.
    pub fn scroll_2d_axis_locked(
        &mut self,
        dx: f32,
        dy: f32,
        viewport: (f32, f32),
        content: (f32, f32),
    ) -> (f32, f32) {
        let axis = match self.locked_axis {
            Some(locked) => locked,
            None if dx.abs() > 0.1 || dy.abs() > 0.1 => {
                let chosen = if dx.abs() >= dy.abs() {
                    ScrollAxis::Horizontal
                } else {
                    ScrollAxis::Vertical
                };
                self.locked_axis = Some(chosen);
                chosen
            }
            None => return (0.0, 0.0),
        };
        match axis {
            ScrollAxis::Horizontal => {
                let prev = self.offset_x;
                self.scroll_by(dx, 0.0, viewport, content);
                (self.offset_x - prev, 0.0)
            }
            ScrollAxis::Vertical => {
                let prev = self.offset_y;
                self.scroll_by(0.0, dy, viewport, content);
                (0.0, self.offset_y - prev)
            }
        }
    }

    /// Scrolls both axes by `(dx, dy)`, clamping cleanly to `[0, max_scroll]`.
    pub fn scroll_by(&mut self, dx: f32, dy: f32, viewport: (f32, f32), content: (f32, f32)) {
        let content = self.effective_content(content);
        let max_x = (content.0 - viewport.0).max(0.0);
        let max_y = (content.1 - viewport.1).max(0.0);
        if dx.is_finite() {
            self.offset_x = (self.offset_x + dx).clamp(0.0, max_x);
        }
        if dy.is_finite() {
            self.offset_y = (self.offset_y + dy).clamp(0.0, max_y);
        }
    }

    /// Computes horizontal overlay scrollbar thumb metrics.
    #[must_use]
    pub fn thumb_metrics_x(
        &self,
        viewport_w: f32,
        content_w: f32,
        track_len: f32,
        min_thumb: f32,
    ) -> ScrollThumbMetrics {
        let content_w = content_w.max(self.measured_content.0);
        compute_thumb(self.offset_x, viewport_w, content_w, track_len, min_thumb)
    }

    /// Computes vertical overlay scrollbar thumb metrics.
    #[must_use]
    pub fn thumb_metrics_y(
        &self,
        viewport_h: f32,
        content_h: f32,
        track_len: f32,
        min_thumb: f32,
    ) -> ScrollThumbMetrics {
        let content_h = content_h.max(self.measured_content.1);
        compute_thumb(self.offset_y, viewport_h, content_h, track_len, min_thumb)
    }

    /// Converts a pointer position along a scrollbar track into a clamped scroll offset.
    #[must_use]
    pub fn offset_from_thumb_drag(
        pointer_pos: f32,
        track_origin: f32,
        track_len: f32,
        thumb_len: f32,
        viewport_len: f32,
        content_len: f32,
    ) -> f32 {
        let max_scroll = (content_len - viewport_len).max(0.0);
        let usable = (track_len - thumb_len).max(0.0);
        if max_scroll <= 0.0 || usable <= 0.0 {
            return 0.0;
        }
        let thumb_pos = (pointer_pos - track_origin - thumb_len * 0.5).clamp(0.0, usable);
        (thumb_pos / usable) * max_scroll
    }

    /// Starts an inertial fling with velocity `(vx, vy)` in logical pixels per second.
    pub fn fling(&mut self, vx: f32, vy: f32) {
        self.velocity_x = if vx.is_finite() { vx } else { 0.0 };
        self.velocity_y = if vy.is_finite() { vy } else { 0.0 };
    }

    /// Advances inertial momentum by `dt_secs`. Returns `false` once settled (zero idle wakeups).
    pub fn tick_momentum(
        &mut self,
        dt_secs: f32,
        viewport: (f32, f32),
        content: (f32, f32),
    ) -> bool {
        if !dt_secs.is_finite() || dt_secs <= 0.0 {
            return self.velocity_x.abs() > 1.0 || self.velocity_y.abs() > 1.0;
        }
        let prev_x = self.offset_x;
        let prev_y = self.offset_y;
        self.scroll_by(
            self.velocity_x * dt_secs,
            self.velocity_y * dt_secs,
            viewport,
            content,
        );
        if (self.offset_x - prev_x).abs() <= f32::EPSILON {
            self.velocity_x = 0.0;
        }
        if (self.offset_y - prev_y).abs() <= f32::EPSILON {
            self.velocity_y = 0.0;
        }
        let decay = (-6.0 * dt_secs).exp();
        self.velocity_x *= decay;
        self.velocity_y *= decay;
        if self.velocity_x.abs() <= 4.0 {
            self.velocity_x = 0.0;
        }
        if self.velocity_y.abs() <= 4.0 {
            self.velocity_y = 0.0;
        }
        self.velocity_x != 0.0 || self.velocity_y != 0.0
    }
}

fn compute_thumb(
    offset: f32,
    viewport_len: f32,
    content_len: f32,
    track_len: f32,
    min_thumb: f32,
) -> ScrollThumbMetrics {
    if content_len <= viewport_len || viewport_len <= 0.0 || track_len <= 0.0 {
        return ScrollThumbMetrics {
            offset: 0.0,
            length: 0.0,
            visible: false,
        };
    }
    let length =
        (viewport_len / content_len * track_len).clamp(min_thumb.min(track_len), track_len);
    let progress = (offset / (content_len - viewport_len)).clamp(0.0, 1.0);
    ScrollThumbMetrics {
        offset: progress * (track_len - length),
        length,
        visible: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_2d_scroll_and_computes_thumb_metrics() {
        let mut s = ScrollState2D::new();
        s.scroll_by(5000.0, -50.0, (400.0, 300.0), (1000.0, 900.0));
        assert_eq!(s.offset_x, 600.0);
        assert_eq!(s.offset_y, 0.0);
        let tx = s.thumb_metrics_x(400.0, 1000.0, 200.0, 20.0);
        assert!(tx.visible && (tx.offset + tx.length - 200.0).abs() < 1e-4);
        let hidden = s.thumb_metrics_y(500.0, 400.0, 200.0, 20.0);
        assert!(!hidden.visible);
    }

    #[test]
    fn thumb_drag_maps_cleanly_and_momentum_settles() {
        let mid = ScrollState2D::offset_from_thumb_drag(110.0, 10.0, 200.0, 40.0, 200.0, 1000.0);
        assert!((mid - 400.0).abs() < 1e-3);

        let mut s = ScrollState2D::new();
        s.fling(0.0, 600.0);
        let mut steps = 0;
        while s.tick_momentum(1.0 / 60.0, (400.0, 300.0), (400.0, 2000.0)) {
            steps += 1;
            assert!(steps < 200, "momentum failed to settle");
        }
        assert!(s.offset_y > 50.0);
        assert_eq!(s.velocity_y, 0.0);
    }

    #[test]
    fn axis_lock_prevents_slow_diagonal_snap_back() {
        let mut s = ScrollState2D::new();
        let vp = (300.0, 200.0);
        let content = (1200.0, 200.0);
        s.begin_gesture();
        // Initial gesture moves predominantly vertically -> locks Vertical.
        let d1 = s.scroll_axis_locked(-1.0, 6.0, ScrollAxis::Horizontal, vp, content);
        assert_eq!(d1, 6.0);
        assert_eq!(s.locked_axis(), Some(ScrollAxis::Vertical));
        // Subsequent slight horizontal jitter must NOT flip back to dx=-4.0.
        let d2 = s.scroll_axis_locked(-4.0, 2.0, ScrollAxis::Horizontal, vp, content);
        assert_eq!(d2, 2.0);
        assert_eq!(s.offset_x, 8.0);
        // Ending the gesture unlocks for the next flick.
        s.end_gesture();
        assert_eq!(s.locked_axis(), None);
        let d3 = s.scroll_axis_locked(10.0, -1.0, ScrollAxis::Horizontal, vp, content);
        assert_eq!(d3, 10.0);
        assert_eq!(s.locked_axis(), Some(ScrollAxis::Horizontal));
    }

    #[test]
    fn scroll_2d_axis_locked_separates_horizontal_and_vertical_gestures() {
        let mut s = ScrollState2D::new();
        let vp = (300.0, 200.0);
        let content = (1000.0, 900.0);
        s.begin_gesture();
        assert_eq!(s.scroll_2d_axis_locked(24.0, 3.0, vp, content), (24.0, 0.0));
        assert_eq!(s.locked_axis(), Some(ScrollAxis::Horizontal));
        assert_eq!(
            s.scroll_2d_axis_locked(12.0, 40.0, vp, content),
            (12.0, 0.0)
        );
        assert_eq!((s.offset_x, s.offset_y), (36.0, 0.0));
        s.end_gesture();
        assert_eq!(s.scroll_2d_axis_locked(4.0, 30.0, vp, content), (0.0, 30.0));
        assert_eq!(s.locked_axis(), Some(ScrollAxis::Vertical));
        assert_eq!((s.offset_x, s.offset_y), (36.0, 30.0));
    }
}
