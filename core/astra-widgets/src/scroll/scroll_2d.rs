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

/// Boundary behavior when scrolling past `0.0` or `max_scroll`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScrollPhysics {
    /// Hard-clamp scroll offsets to `[0, max_scroll]`.
    #[default]
    Clamp,
    /// macOS / Flutter-style rubber-band overscroll with damped resistance and spring-back.
    Bouncing,
}

/// Clamped 2D scroll offset and momentum velocity for scrollable lists, tables, canvases, and docs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ScrollState2D {
    pub offset_x: f32,
    pub offset_y: f32,
    pub velocity_x: f32,
    pub velocity_y: f32,
    /// Boundary physics mode (defaults to [`ScrollPhysics::Clamp`]).
    #[serde(default)]
    pub physics: ScrollPhysics,
    /// Transient rubber-band overscroll displacement along X (non-zero only under `Bouncing`).
    #[serde(skip)]
    pub overscroll_x: f32,
    /// Transient rubber-band overscroll displacement along Y (non-zero only under `Bouncing`).
    #[serde(skip)]
    pub overscroll_y: f32,
    #[serde(skip)]
    overscroll_vx: f32,
    #[serde(skip)]
    overscroll_vy: f32,
    #[serde(skip)]
    locked_axis: Option<ScrollAxis>,
    #[serde(skip)]
    gesture_active: bool,
    #[serde(skip)]
    ignoring_momentum_tail: bool,
    #[serde(skip)]
    in_momentum_phase: bool,
    #[serde(skip)]
    last_gesture_ended_secs: Option<f64>,
    #[serde(skip)]
    last_bounce_ended_secs: Option<f64>,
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
            physics: ScrollPhysics::Clamp,
            overscroll_x: 0.0,
            overscroll_y: 0.0,
            overscroll_vx: 0.0,
            overscroll_vy: 0.0,
            locked_axis: None,
            gesture_active: false,
            ignoring_momentum_tail: false,
            in_momentum_phase: false,
            last_gesture_ended_secs: None,
            last_bounce_ended_secs: None,
            last_activity_secs: None,
            measured_content: (0.0, 0.0),
        }
    }

    /// Configures the boundary physics mode (builder-style).
    #[must_use]
    pub const fn with_physics(mut self, physics: ScrollPhysics) -> Self {
        self.physics = physics;
        self
    }

    /// Returns the combined visual scroll offset `(offset_x + overscroll_x, offset_y + overscroll_y)`.
    #[must_use]
    pub const fn visual_offset(&self) -> (f32, f32) {
        (
            self.offset_x + self.overscroll_x,
            self.offset_y + self.overscroll_y,
        )
    }

    /// Returns the current transient overscroll displacement `(overscroll_x, overscroll_y)`.
    #[must_use]
    pub const fn overscroll(&self) -> (f32, f32) {
        (self.overscroll_x, self.overscroll_y)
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

    /// Clears any axis lock and marks an active drag/wheel gesture so spring-back pauses.
    pub fn begin_gesture(&mut self) {
        self.locked_axis = None;
        self.gesture_active = true;
        self.velocity_x = 0.0;
        self.velocity_y = 0.0;
        self.overscroll_vx = 0.0;
        self.overscroll_vy = 0.0;
    }

    /// Clears any axis lock and releases the gesture so elastic spring-back can engage.
    pub fn end_gesture(&mut self) {
        self.locked_axis = None;
        self.gesture_active = false;
    }

    /// Returns `true` while a pointer/trackpad scroll gesture is actively held.
    #[must_use]
    pub const fn is_gesture_active(&self) -> bool {
        self.gesture_active
    }

    /// Starts a platform wheel/trackpad gesture at `now_secs`.
    ///
    /// Returns `false` if this `Started` event arrives within `220ms` of a bounce release
    /// (filtering out winit's fake `TouchPhase::Started` emitted for macOS
    /// `NSEvent::momentumPhase::Began`), keeping [`Self::is_ignoring_momentum_tail`] `true`.
    ///
    /// When the platform exposes exact momentum phase (e.g. AppKit `NSEvent::momentumPhase`),
    /// prefer [`Self::begin_wheel_gesture_with_momentum`].
    pub fn begin_wheel_gesture(&mut self, now_secs: f64) -> bool {
        if let Some(ended) = self.last_bounce_ended_secs {
            if now_secs.is_finite() && now_secs - ended < 0.22 {
                self.ignoring_momentum_tail = true;
                return false;
            }
        }
        // A second `Started` arriving shortly after a normal `Ended` (where overscroll was 0)
        // is macOS AppKit's `NSEvent::momentumPhase::Began`, NOT a new finger touch.
        let inferred_momentum = self
            .last_gesture_ended_secs
            .is_some_and(|ended| now_secs.is_finite() && now_secs - ended < 0.22);
        self.begin_wheel_gesture_with_momentum(now_secs, inferred_momentum)
    }

    /// Starts a platform wheel/trackpad gesture using exact OS momentum information.
    ///
    /// On macOS, pass `astra_render_wgpu::platform::window_chrome::macos_current_event_is_momentum()`
    /// (or `astra_app::input::is_scroll_momentum_event()`) to distinguish real finger drags from
    /// AppKit `NSEvent::momentumPhase::Began` without relying on the `220ms` timing heuristic.
    pub fn begin_wheel_gesture_with_momentum(&mut self, now_secs: f64, is_momentum: bool) -> bool {
        if is_momentum && self.ignoring_momentum_tail {
            return false;
        }
        if is_momentum {
            if let Some(ended) = self.last_bounce_ended_secs {
                if now_secs.is_finite() && now_secs - ended < 0.22 {
                    self.ignoring_momentum_tail = true;
                    return false;
                }
            }
        }
        self.in_momentum_phase = is_momentum;
        self.ignoring_momentum_tail = false;
        self.last_bounce_ended_secs = None;
        self.begin_gesture();
        true
    }

    /// Ends a platform wheel/trackpad gesture at `now_secs`.
    ///
    /// Returns `true` if the view was overscrolled (so callers should wake the spring loop
    /// immediately and ignore the trailing momentum stream until the next real touch).
    pub fn end_wheel_gesture(&mut self, now_secs: f64) -> bool {
        let overscrolled = self.overscroll_x != 0.0 || self.overscroll_y != 0.0;
        self.in_momentum_phase = false;
        self.last_gesture_ended_secs = now_secs.is_finite().then_some(now_secs);
        if overscrolled {
            self.ignoring_momentum_tail = true;
            self.last_bounce_ended_secs = now_secs.is_finite().then_some(now_secs);
        } else {
            self.ignoring_momentum_tail = false;
        }
        self.end_gesture();
        overscrolled
    }

    /// Returns `true` while trailing post-bounce momentum events should be ignored.
    #[must_use]
    pub const fn is_ignoring_momentum_tail(&self) -> bool {
        self.ignoring_momentum_tail
    }

    /// Returns `true` when the active scroll cycle was inferred to be AppKit post-release
    /// momentum (`NSEvent::momentumPhase::Began`) rather than a live finger drag.
    #[must_use]
    pub const fn is_in_momentum_phase(&self) -> bool {
        self.in_momentum_phase
    }

    /// Auto-releases an active gesture ONLY when in post-release momentum (`is_in_momentum_phase`)
    /// or when stalled without movement for `idle_secs` — never snaps back under a live finger hold.
    pub fn release_if_idle(&mut self, now_secs: f64, idle_secs: f64) -> bool {
        if !self.gesture_active || (self.overscroll_x == 0.0 && self.overscroll_y == 0.0) {
            return false;
        }
        if !self.in_momentum_phase {
            return false;
        }
        let Some(last) = self.last_activity_secs else {
            return false;
        };
        if now_secs.is_finite() && now_secs - last >= idle_secs {
            return self.end_wheel_gesture(now_secs);
        }
        false
    }

    /// Advances ONLY the overdamped overscroll rebound spring without re-clamping `offset_x`/`offset_y`.
    ///
    /// Safe for callers that manage their own content bounds; returns `false` once settled.
    pub fn tick_bounce(&mut self, dt_secs: f32) -> bool {
        if !dt_secs.is_finite() || dt_secs <= 0.0 {
            return self.overscroll_x != 0.0 || self.overscroll_y != 0.0;
        }
        if self.physics == ScrollPhysics::Bouncing {
            let dt = dt_secs.min(1.0 / 30.0);
            step_critical_spring(&mut self.overscroll_x, &mut self.overscroll_vx, dt);
            step_critical_spring(&mut self.overscroll_y, &mut self.overscroll_vy, dt);
        } else {
            self.overscroll_x = 0.0;
            self.overscroll_y = 0.0;
            self.overscroll_vx = 0.0;
            self.overscroll_vy = 0.0;
        }
        self.overscroll_x != 0.0 || self.overscroll_y != 0.0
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
                let prev = self.visual_offset().0;
                self.scroll_by(delta, 0.0, viewport, content);
                (prev, self.visual_offset().0)
            }
            ScrollAxis::Vertical => {
                let prev = self.visual_offset().1;
                self.scroll_by(0.0, delta, viewport, content);
                (prev, self.visual_offset().1)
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
                let prev = self.visual_offset().0;
                self.scroll_by(dx, 0.0, viewport, content);
                (self.visual_offset().0 - prev, 0.0)
            }
            ScrollAxis::Vertical => {
                let prev = self.visual_offset().1;
                self.scroll_by(0.0, dy, viewport, content);
                (0.0, self.visual_offset().1 - prev)
            }
        }
    }

    /// Scrolls both axes by `(dx, dy)`, clamping cleanly to `[0, max_scroll]` under
    /// [`ScrollPhysics::Clamp`] or applying damped rubber-band overscroll under
    /// [`ScrollPhysics::Bouncing`].
    pub fn scroll_by(&mut self, dx: f32, dy: f32, viewport: (f32, f32), content: (f32, f32)) {
        let content = self.effective_content(content);
        let max_x = (content.0 - viewport.0).max(0.0);
        let max_y = (content.1 - viewport.1).max(0.0);
        match self.physics {
            ScrollPhysics::Clamp => {
                if dx.is_finite() {
                    self.offset_x = (self.offset_x + dx).clamp(0.0, max_x);
                }
                if dy.is_finite() {
                    self.offset_y = (self.offset_y + dy).clamp(0.0, max_y);
                }
                self.overscroll_x = 0.0;
                self.overscroll_y = 0.0;
            }
            ScrollPhysics::Bouncing => {
                if dx.is_finite() {
                    apply_bouncing_axis(
                        &mut self.offset_x,
                        &mut self.overscroll_x,
                        dx,
                        max_x,
                        viewport.0,
                    );
                }
                if dy.is_finite() {
                    apply_bouncing_axis(
                        &mut self.offset_y,
                        &mut self.overscroll_y,
                        dy,
                        max_y,
                        viewport.1,
                    );
                }
            }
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

    /// Advances inertial momentum and elastic spring-back by `dt_secs`.
    /// Returns `false` once settled (zero idle wakeups).
    ///
    /// If `self.effective_content(content)` is `(0.0, 0.0)`, delegates to [`Self::tick_bounce`]
    /// instead of silently clamping `offset_x`/`offset_y` to `0.0`. Call [`Self::tick_bounce`]
    /// directly when you manage your own content bounds.
    pub fn tick_momentum(
        &mut self,
        dt_secs: f32,
        viewport: (f32, f32),
        content: (f32, f32),
    ) -> bool {
        let effective = self.effective_content(content);
        if effective.0 <= 0.0 && effective.1 <= 0.0 {
            return self.tick_bounce(dt_secs);
        }
        if !dt_secs.is_finite() || dt_secs <= 0.0 {
            return self.velocity_x.abs() > 1.0
                || self.velocity_y.abs() > 1.0
                || self.overscroll_x != 0.0
                || self.overscroll_y != 0.0;
        }
        let prev_x = self.offset_x;
        let prev_y = self.offset_y;
        let prev_ox = self.overscroll_x;
        let prev_oy = self.overscroll_y;
        self.scroll_by(
            self.velocity_x * dt_secs,
            self.velocity_y * dt_secs,
            viewport,
            content,
        );
        let x_hit_bound = (self.offset_x - prev_x).abs() <= f32::EPSILON
            && (self.overscroll_x - prev_ox).abs() <= f32::EPSILON;
        let y_hit_bound = (self.offset_y - prev_y).abs() <= f32::EPSILON
            && (self.overscroll_y - prev_oy).abs() <= f32::EPSILON;
        if x_hit_bound {
            self.velocity_x = 0.0;
        }
        if y_hit_bound {
            self.velocity_y = 0.0;
        }
        // Exponential drag; stronger damping while stretched past bounds so flings rebound gently.
        let vx_rate = if self.overscroll_x != 0.0 { -18.0 } else { -6.0 };
        let vy_rate = if self.overscroll_y != 0.0 { -18.0 } else { -6.0 };
        self.velocity_x *= (vx_rate * dt_secs).exp();
        self.velocity_y *= (vy_rate * dt_secs).exp();
        if self.velocity_x.abs() <= 4.0 {
            self.velocity_x = 0.0;
        }
        if self.velocity_y.abs() <= 4.0 {
            self.velocity_y = 0.0;
        }
        if self.physics == ScrollPhysics::Bouncing {
            // Critically-damped spring starts at v=0 (no frame-1 snap/jumpscare) and glides to 0.
            let dt = dt_secs.min(1.0 / 30.0);
            step_critical_spring(&mut self.overscroll_x, &mut self.overscroll_vx, dt);
            step_critical_spring(&mut self.overscroll_y, &mut self.overscroll_vy, dt);
        } else {
            self.overscroll_x = 0.0;
            self.overscroll_y = 0.0;
            self.overscroll_vx = 0.0;
            self.overscroll_vy = 0.0;
        }
        self.velocity_x != 0.0
            || self.velocity_y != 0.0
            || self.overscroll_x != 0.0
            || self.overscroll_y != 0.0
    }
}

/// Apple `UIScrollView` / `NSScrollView` rubber-band constant (WWDC 2018 *Designing Fluid Interfaces*).
const RUBBER_BAND_C: f32 = 0.55;
/// Tight desktop visual overscroll cap (px) so panes peek cleanly without floating away.
pub const MAX_RUBBER_BAND_PX: f32 = 32.0;

/// Maps an unbounded pull distance `raw` (in logical px) to a damped visual overscroll distance.
/// Closed-form so `10 × 10px` equals `1 × 100px`.
fn rubber_band(raw: f32, dimension: f32) -> f32 {
    let d = dimension.clamp(1.0, MAX_RUBBER_BAND_PX);
    let abs = raw.abs();
    let damped = (1.0 - (1.0 / ((abs * RUBBER_BAND_C / d) + 1.0))) * d;
    damped.copysign(raw)
}

/// Exact inverse of [`rubber_band`], recovering the unbounded pull distance from visual overscroll.
fn inverse_rubber_band(visual: f32, dimension: f32) -> f32 {
    let d = dimension.clamp(1.0, MAX_RUBBER_BAND_PX);
    let abs = visual.abs().min(d * 0.99);
    if abs <= f32::EPSILON {
        return 0.0;
    }
    let raw = (abs * d) / (RUBBER_BAND_C * (d - abs));
    raw.copysign(visual)
}

/// Advances an overdamped viscous spring toward `0.0` (`zeta = 2.4`) so overscroll oozes
/// smoothly back to rest without snapping or bouncing.
fn step_critical_spring(pos: &mut f32, vel: &mut f32, dt: f32) {
    if *pos == 0.0 && *vel == 0.0 {
        return;
    }
    const OMEGA: f32 = 8.5;
    const ZETA: f32 = 2.4;
    let accel = -OMEGA * OMEGA * *pos - 2.0 * ZETA * OMEGA * *vel;
    *vel += accel * dt;
    *pos += *vel * dt;
    if pos.abs() < 0.2 && vel.abs() < 1.0 {
        *pos = 0.0;
        *vel = 0.0;
    }
}

/// Applies one axis of scroll delta using Apple's closed-form rubber-band equation.
fn apply_bouncing_axis(
    offset: &mut f32,
    overscroll: &mut f32,
    mut delta: f32,
    max_scroll: f32,
    viewport_len: f32,
) {
    // Returning toward 0 from overscroll consumes overscroll 1:1 for crisp finger tracking.
    if *overscroll != 0.0 && delta.signum() != overscroll.signum() {
        let next = *overscroll + delta;
        if next.signum() == overscroll.signum() {
            *overscroll = next;
            return;
        }
        delta = next;
        *overscroll = 0.0;
    }

    let unclamped = *offset + delta;
    let clamped = unclamped.clamp(0.0, max_scroll);
    *offset = clamped;

    let excess = unclamped - clamped;
    if excess != 0.0 {
        let extent = viewport_len.max(1.0);
        let raw_next = inverse_rubber_band(*overscroll, extent) + excess;
        *overscroll = rubber_band(raw_next, extent);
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

    #[test]
    fn bouncing_physics_applies_resistance_and_springs_back_to_zero() {
        let mut s = ScrollState2D::new().with_physics(ScrollPhysics::Bouncing);
        let vp = (400.0, 300.0);
        let content = (400.0, 900.0);

        // Pull past top edge: clamped offset stays 0, overscroll goes negative with damping.
        s.scroll_by(0.0, -100.0, vp, content);
        assert_eq!(s.offset_y, 0.0);
        let first_pull = s.overscroll_y;
        assert!(first_pull < 0.0 && first_pull > -100.0);
        assert!((s.visual_offset().1 - first_pull).abs() < 1e-4);

        // Second equal pull adds strictly less displacement (diminishing rubber-band resistance).
        s.scroll_by(0.0, -100.0, vp, content);
        let second_delta = s.overscroll_y - first_pull;
        assert!(second_delta < 0.0 && second_delta.abs() < first_pull.abs());

        // Spring-back settles cleanly to 0.0 so idle wakeups stop.
        let mut steps = 0;
        while s.tick_momentum(1.0 / 60.0, vp, content) {
            steps += 1;
            assert!(steps < 360, "bouncing overscroll failed to settle");
        }
        assert_eq!(s.overscroll_y, 0.0);
        assert_eq!(s.offset_y, 0.0);

        // Pull past bottom edge: clamped offset stays at max (600), overscroll goes positive.
        s.scroll_by(0.0, 800.0, vp, content);
        assert_eq!(s.offset_y, 600.0);
        assert!(s.overscroll_y > 0.0);
        // Pulling back toward 0 consumes overscroll 1:1 before moving offset_y.
        let before = s.overscroll_y;
        s.scroll_by(0.0, -10.0, vp, content);
        assert!((s.overscroll_y - (before - 10.0)).abs() < 1e-4);
        assert_eq!(s.offset_y, 600.0);
    }

    #[test]
    fn wheel_gesture_suppresses_appkit_momentum_tail_and_tick_bounce_preserves_offset() {
        let mut s = ScrollState2D::new().with_physics(ScrollPhysics::Bouncing);
        let vp = (400.0, 300.0);
        let content = (400.0, 900.0);

        assert!(s.begin_wheel_gesture(1.0));
        s.scroll_by(0.0, 700.0, vp, content);
        assert_eq!(s.offset_y, 600.0);
        assert!(s.overscroll_y > 0.0);

        // Ending while overscrolled signals spring wakeup & starts ignoring momentum tail.
        assert!(s.end_wheel_gesture(1.2));
        assert!(s.is_ignoring_momentum_tail());

        // Fake TouchPhase::Started arriving 50ms later (AppKit momentumPhase::Began) is suppressed.
        assert!(!s.begin_wheel_gesture(1.25));
        assert!(s.is_ignoring_momentum_tail());

        // Real new gesture after 220ms is accepted.
        assert!(s.begin_wheel_gesture(1.50));
        assert!(!s.is_ignoring_momentum_tail());

        // `tick_bounce` settles overscroll without ever re-clamping `offset_y`.
        s.end_wheel_gesture(1.6);
        let mut steps = 0;
        while s.tick_bounce(1.0 / 60.0) {
            steps += 1;
            assert!(steps < 360, "tick_bounce failed to settle");
        }
        assert_eq!(s.overscroll_y, 0.0);
        assert_eq!(s.offset_y, 600.0);
    }

    #[test]
    fn release_if_idle_recovers_from_delayed_touch_ended() {
        let mut s = ScrollState2D::new().with_physics(ScrollPhysics::Bouncing);
        let vp = (400.0, 300.0);
        let content = (400.0, 900.0);

        // Live finger drag: never auto-releases even when held idle past `idle_secs`.
        assert!(s.begin_wheel_gesture(1.0));
        assert!(!s.is_in_momentum_phase());
        s.scroll_by(0.0, 700.0, vp, content);
        s.mark_activity(1.02);
        assert!(!s.release_if_idle(2.0, 0.06));
        assert!(s.is_gesture_active());

        // Reset to normal end (no overscroll), then AppKit momentum start 20ms later.
        let mut m = ScrollState2D::new().with_physics(ScrollPhysics::Bouncing);
        assert!(m.begin_wheel_gesture(1.0));
        assert!(!m.end_wheel_gesture(1.10));
        assert!(m.begin_wheel_gesture(1.12));
        assert!(m.is_in_momentum_phase());
        m.scroll_by(0.0, 700.0, vp, content);
        m.mark_activity(1.14);
        assert!(!m.release_if_idle(1.16, 0.06));
        assert!(m.release_if_idle(1.22, 0.06));
        assert!(!m.is_gesture_active());
        assert!(m.is_ignoring_momentum_tail());
    }
}
