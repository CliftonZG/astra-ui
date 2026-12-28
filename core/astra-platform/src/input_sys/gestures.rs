//! Multiplatform gesture recognition (tap, double-tap, long-press, drag, pinch-zoom, swipe).

use crate::input::{PointerButton, PointerEvent};
use serde::{Deserialize, Serialize};

/// Tunable thresholds for [`GestureRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GestureConfig {
    /// Minimum movement in logical pixels before a press becomes a drag.
    pub touch_slop: f32,
    /// Maximum elapsed time in milliseconds between taps to recognize a double-tap.
    pub double_tap_timeout_ms: u64,
    /// Maximum distance in logical pixels between consecutive taps for a double-tap.
    pub double_tap_slop: f32,
    /// Hold duration in milliseconds required to emit a long-press.
    pub long_press_timeout_ms: u64,
    /// Minimum total displacement in logical pixels for a drag end to emit a swipe.
    pub swipe_min_distance: f32,
    /// Minimum speed in logical pixels per second for a drag end to emit a swipe.
    pub swipe_min_velocity: f32,
}

impl Default for GestureConfig {
    fn default() -> Self {
        Self {
            touch_slop: 8.0,
            double_tap_timeout_ms: 300,
            double_tap_slop: 24.0,
            long_press_timeout_ms: 500,
            swipe_min_distance: 48.0,
            swipe_min_velocity: 300.0,
        }
    }
}

/// Cardinal direction of a recognized swipe gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SwipeDirection {
    Left,
    Right,
    Up,
    Down,
}

/// High-level gesture emitted by [`GestureRecognizer`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum GestureEvent {
    Tap {
        x: f32,
        y: f32,
    },
    DoubleTap {
        x: f32,
        y: f32,
    },
    LongPress {
        x: f32,
        y: f32,
    },
    DragStart {
        x: f32,
        y: f32,
    },
    DragUpdate {
        x: f32,
        y: f32,
        delta_x: f32,
        delta_y: f32,
        velocity_x: f32,
        velocity_y: f32,
    },
    DragEnd {
        x: f32,
        y: f32,
        velocity_x: f32,
        velocity_y: f32,
    },
    PinchZoom {
        magnification: f32,
        scale: f32,
    },
    Swipe {
        direction: SwipeDirection,
        velocity_x: f32,
        velocity_y: f32,
    },
}

#[derive(Debug, Clone, Copy)]
struct ActivePointer {
    start_x: f32,
    start_y: f32,
    last_x: f32,
    last_y: f32,
    down_ms: u64,
    last_ms: u64,
    dragging: bool,
    long_pressed: bool,
    velocity_x: f32,
    velocity_y: f32,
}

#[derive(Debug, Clone, Copy)]
struct LastTap {
    x: f32,
    y: f32,
    timestamp_ms: u64,
}

/// Stateful pure-Rust gesture recognizer turning raw [`PointerEvent`] streams
/// into high-level [`GestureEvent`]s.
#[derive(Debug, Clone)]
pub struct GestureRecognizer {
    config: GestureConfig,
    active: Option<ActivePointer>,
    last_tap: Option<LastTap>,
    pinch_scale: f32,
}

impl Default for GestureRecognizer {
    fn default() -> Self {
        Self::new()
    }
}

impl GestureRecognizer {
    /// Creates a recognizer with default [`GestureConfig`] thresholds.
    pub fn new() -> Self {
        Self::with_config(GestureConfig::default())
    }

    /// Creates a recognizer with custom thresholds.
    pub fn with_config(config: GestureConfig) -> Self {
        Self {
            config,
            active: None,
            last_tap: None,
            pinch_scale: 1.0,
        }
    }

    /// Returns the active gesture configuration.
    pub fn config(&self) -> &GestureConfig {
        &self.config
    }

    /// Resets in-flight pointer, tap, and pinch tracking state.
    pub fn reset(&mut self) {
        self.active = None;
        self.last_tap = None;
        self.pinch_scale = 1.0;
    }

    /// Returns the current cumulative pinch zoom scale factor.
    pub fn pinch_scale(&self) -> f32 {
        self.pinch_scale
    }

    /// Advances time-based gesture timers (long-press and double-tap expiration).
    pub fn poll_timeout(&mut self, now_ms: u64) -> Vec<GestureEvent> {
        let mut events = Vec::new();
        if let Some(last) = self.last_tap {
            if now_ms.saturating_sub(last.timestamp_ms) > self.config.double_tap_timeout_ms {
                self.last_tap = None;
            }
        }
        if let Some(active) = self.active.as_mut() {
            if !active.dragging
                && !active.long_pressed
                && now_ms.saturating_sub(active.down_ms) >= self.config.long_press_timeout_ms
            {
                active.long_pressed = true;
                events.push(GestureEvent::LongPress {
                    x: active.start_x,
                    y: active.start_y,
                });
            }
        }
        events
    }

    /// Processes a raw [`PointerEvent`] at `timestamp_ms` and returns recognized gestures.
    pub fn handle_pointer(&mut self, event: &PointerEvent, timestamp_ms: u64) -> Vec<GestureEvent> {
        let mut events = Vec::new();
        match *event {
            PointerEvent::Down {
                x,
                y,
                button: PointerButton::Primary,
            } => {
                self.active = Some(ActivePointer {
                    start_x: x,
                    start_y: y,
                    last_x: x,
                    last_y: y,
                    down_ms: timestamp_ms,
                    last_ms: timestamp_ms,
                    dragging: false,
                    long_pressed: false,
                    velocity_x: 0.0,
                    velocity_y: 0.0,
                });
            }
            PointerEvent::Move { x, y } => {
                events.extend(self.handle_move(x, y, timestamp_ms));
            }
            PointerEvent::Up {
                x,
                y,
                button: PointerButton::Primary,
            } => {
                events.extend(self.handle_up(x, y, timestamp_ms));
            }
            PointerEvent::Pinch { magnification } => {
                let factor = if magnification.is_finite() && magnification > 0.0 {
                    magnification
                } else {
                    1.0
                };
                self.pinch_scale = (self.pinch_scale * factor).max(f32::EPSILON);
                events.push(GestureEvent::PinchZoom {
                    magnification: factor,
                    scale: self.pinch_scale,
                });
            }
            PointerEvent::TouchDown { id: 0, x, y } => {
                self.active = Some(ActivePointer {
                    start_x: x,
                    start_y: y,
                    last_x: x,
                    last_y: y,
                    down_ms: timestamp_ms,
                    last_ms: timestamp_ms,
                    dragging: false,
                    long_pressed: false,
                    velocity_x: 0.0,
                    velocity_y: 0.0,
                });
            }
            PointerEvent::TouchMove { id: 0, x, y } => {
                events.extend(self.handle_move(x, y, timestamp_ms));
            }
            PointerEvent::TouchUp { id: 0, x, y } => {
                events.extend(self.handle_up(x, y, timestamp_ms));
            }
            PointerEvent::TouchCancel { id: 0 } => {
                self.active = None;
            }
            PointerEvent::Down { .. }
            | PointerEvent::Up { .. }
            | PointerEvent::Scroll { .. }
            | PointerEvent::TouchDown { .. }
            | PointerEvent::TouchMove { .. }
            | PointerEvent::TouchUp { .. }
            | PointerEvent::TouchCancel { .. } => {}
        }
        events
    }

    fn handle_move(&mut self, x: f32, y: f32, timestamp_ms: u64) -> Vec<GestureEvent> {
        let mut events = Vec::new();
        let Some(active) = self.active.as_mut() else {
            return events;
        };

        let total_dx = x - active.start_x;
        let total_dy = y - active.start_y;
        let total_dist = distance(total_dx, total_dy);

        if !active.dragging {
            if total_dist < self.config.touch_slop {
                return events;
            }
            active.dragging = true;
            active.long_pressed = false;
            events.push(GestureEvent::DragStart {
                x: active.start_x,
                y: active.start_y,
            });
        }

        let delta_x = x - active.last_x;
        let delta_y = y - active.last_y;
        let (vx, vy) = compute_velocity(
            delta_x,
            delta_y,
            timestamp_ms.saturating_sub(active.last_ms),
        );
        active.last_x = x;
        active.last_y = y;
        active.last_ms = timestamp_ms;
        active.velocity_x = vx;
        active.velocity_y = vy;

        events.push(GestureEvent::DragUpdate {
            x,
            y,
            delta_x,
            delta_y,
            velocity_x: vx,
            velocity_y: vy,
        });
        events
    }

    fn handle_up(&mut self, x: f32, y: f32, timestamp_ms: u64) -> Vec<GestureEvent> {
        let mut events = self.poll_timeout(timestamp_ms);
        let Some(active) = self.active.take() else {
            return events;
        };

        if active.dragging {
            let dt_ms = timestamp_ms.saturating_sub(active.last_ms);
            let (vx, vy) = if dt_ms > 0 {
                compute_velocity(x - active.last_x, y - active.last_y, dt_ms)
            } else {
                (active.velocity_x, active.velocity_y)
            };
            let (vx, vy) = if vx == 0.0 && vy == 0.0 {
                (active.velocity_x, active.velocity_y)
            } else {
                (vx, vy)
            };
            events.push(GestureEvent::DragEnd {
                x,
                y,
                velocity_x: vx,
                velocity_y: vy,
            });

            let total_dx = x - active.start_x;
            let total_dy = y - active.start_y;
            let total_dist = distance(total_dx, total_dy);
            let speed = distance(vx, vy);
            if total_dist >= self.config.swipe_min_distance
                && speed >= self.config.swipe_min_velocity
            {
                let direction = swipe_direction(total_dx, total_dy);
                events.push(GestureEvent::Swipe {
                    direction,
                    velocity_x: vx,
                    velocity_y: vy,
                });
            }
            self.last_tap = None;
            return events;
        }

        if active.long_pressed {
            self.last_tap = None;
            return events;
        }

        let is_double = self.last_tap.is_some_and(|last| {
            timestamp_ms.saturating_sub(last.timestamp_ms) <= self.config.double_tap_timeout_ms
                && distance(x - last.x, y - last.y) <= self.config.double_tap_slop
        });

        if is_double {
            self.last_tap = None;
            events.push(GestureEvent::DoubleTap { x, y });
        } else {
            self.last_tap = Some(LastTap { x, y, timestamp_ms });
            events.push(GestureEvent::Tap { x, y });
        }
        events
    }
}

fn distance(dx: f32, dy: f32) -> f32 {
    (dx * dx + dy * dy).sqrt()
}

fn compute_velocity(dx: f32, dy: f32, dt_ms: u64) -> (f32, f32) {
    if dt_ms == 0 {
        return (0.0, 0.0);
    }
    let dt_secs = dt_ms as f32 / 1000.0;
    (dx / dt_secs, dy / dt_secs)
}

fn swipe_direction(dx: f32, dy: f32) -> SwipeDirection {
    if dx.abs() >= dy.abs() {
        if dx >= 0.0 {
            SwipeDirection::Right
        } else {
            SwipeDirection::Left
        }
    } else if dy >= 0.0 {
        SwipeDirection::Down
    } else {
        SwipeDirection::Up
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn down(x: f32, y: f32) -> PointerEvent {
        PointerEvent::Down {
            x,
            y,
            button: PointerButton::Primary,
        }
    }

    fn up(x: f32, y: f32) -> PointerEvent {
        PointerEvent::Up {
            x,
            y,
            button: PointerButton::Primary,
        }
    }

    #[test]
    fn tap_and_double_tap_within_timeout_and_slop() {
        let mut r = GestureRecognizer::new();
        assert!(r.handle_pointer(&down(10.0, 20.0), 100).is_empty());
        assert_eq!(
            r.handle_pointer(&up(12.0, 21.0), 140),
            vec![GestureEvent::Tap { x: 12.0, y: 21.0 }]
        );

        assert!(r.handle_pointer(&down(14.0, 22.0), 260).is_empty());
        assert_eq!(
            r.handle_pointer(&up(14.0, 22.0), 300),
            vec![GestureEvent::DoubleTap { x: 14.0, y: 22.0 }]
        );
        // Next tap after a double-tap starts a fresh tap sequence.
        assert!(r.handle_pointer(&down(14.0, 22.0), 400).is_empty());
        assert_eq!(
            r.handle_pointer(&up(14.0, 22.0), 420),
            vec![GestureEvent::Tap { x: 14.0, y: 22.0 }]
        );
    }

    #[test]
    fn double_tap_expires_after_timeout_or_distance() {
        let mut r = GestureRecognizer::new();
        r.handle_pointer(&down(0.0, 0.0), 0);
        assert_eq!(
            r.handle_pointer(&up(0.0, 0.0), 50),
            vec![GestureEvent::Tap { x: 0.0, y: 0.0 }]
        );
        r.handle_pointer(&down(0.0, 0.0), 400);
        assert_eq!(
            r.handle_pointer(&up(0.0, 0.0), 420),
            vec![GestureEvent::Tap { x: 0.0, y: 0.0 }]
        );
        r.handle_pointer(&down(100.0, 0.0), 500);
        assert_eq!(
            r.handle_pointer(&up(100.0, 0.0), 520),
            vec![GestureEvent::Tap { x: 100.0, y: 0.0 }]
        );
    }

    #[test]
    fn long_press_emits_once_and_suppresses_tap() {
        let mut r = GestureRecognizer::new();
        r.handle_pointer(&down(50.0, 60.0), 100);
        assert!(r.poll_timeout(599).is_empty());
        assert_eq!(
            r.poll_timeout(600),
            vec![GestureEvent::LongPress { x: 50.0, y: 60.0 }]
        );
        assert!(r.poll_timeout(900).is_empty());
        assert!(r.handle_pointer(&up(50.0, 60.0), 950).is_empty());
    }

    #[test]
    fn drag_respects_slop_and_computes_velocity() {
        let mut r = GestureRecognizer::new();
        r.handle_pointer(&down(0.0, 0.0), 0);
        assert!(r
            .handle_pointer(&PointerEvent::Move { x: 3.0, y: 4.0 }, 50)
            .is_empty());
        let evs = r.handle_pointer(&PointerEvent::Move { x: 10.0, y: 0.0 }, 100);
        assert_eq!(
            evs,
            vec![
                GestureEvent::DragStart { x: 0.0, y: 0.0 },
                GestureEvent::DragUpdate {
                    x: 10.0,
                    y: 0.0,
                    delta_x: 10.0,
                    delta_y: 0.0,
                    velocity_x: 100.0,
                    velocity_y: 0.0,
                },
            ]
        );
        assert_eq!(
            r.handle_pointer(&up(20.0, 0.0), 200),
            vec![GestureEvent::DragEnd {
                x: 20.0,
                y: 0.0,
                velocity_x: 100.0,
                velocity_y: 0.0
            }]
        );
    }

    #[test]
    fn swipe_emits_for_fast_long_drag() {
        let mut r = GestureRecognizer::new();
        r.handle_pointer(&down(0.0, 0.0), 0);
        r.handle_pointer(&PointerEvent::Move { x: 100.0, y: 5.0 }, 100);
        let end = r.handle_pointer(&up(120.0, 5.0), 120);
        assert_eq!(end.len(), 2);
        assert!(matches!(end[0], GestureEvent::DragEnd { .. }));
        assert_eq!(
            end[1],
            GestureEvent::Swipe {
                direction: SwipeDirection::Right,
                velocity_x: 1000.0,
                velocity_y: 0.0
            }
        );
    }

    #[test]
    fn pinch_zoom_accumulates_scale_and_ignores_invalid_values() {
        let mut r = GestureRecognizer::new();
        assert_eq!(
            r.handle_pointer(&PointerEvent::Pinch { magnification: 1.5 }, 0),
            vec![GestureEvent::PinchZoom {
                magnification: 1.5,
                scale: 1.5
            }]
        );
        assert_eq!(
            r.handle_pointer(
                &PointerEvent::Pinch {
                    magnification: f32::NAN
                },
                10
            ),
            vec![GestureEvent::PinchZoom {
                magnification: 1.0,
                scale: 1.5
            }]
        );
        assert!((r.pinch_scale() - 1.5).abs() < 1e-6);
    }

    #[test]
    fn secondary_button_is_ignored() {
        let mut r = GestureRecognizer::new();
        assert!(r
            .handle_pointer(
                &PointerEvent::Down {
                    x: 1.0,
                    y: 2.0,
                    button: PointerButton::Secondary
                },
                0
            )
            .is_empty());
        assert!(r
            .handle_pointer(
                &PointerEvent::Up {
                    x: 1.0,
                    y: 2.0,
                    button: PointerButton::Secondary
                },
                50
            )
            .is_empty());
    }
}
