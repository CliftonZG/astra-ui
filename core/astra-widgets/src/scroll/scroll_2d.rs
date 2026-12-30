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

}

mod physics;
use physics::*;
pub use physics::MAX_RUBBER_BAND_PX;
