use serde::{Deserialize, Serialize};

use crate::easing::TweenSpec;
use crate::spring::{SpringSpec, SpringState};

/// Linear interpolation contract for animatable value types.
pub trait Lerp: Copy + PartialEq + Sized {
    /// Interpolates between `self` (`t = 0.0`) and `other` (`t = 1.0`).
    ///
    /// Values of `t` outside `[0.0, 1.0]` are permitted so underdamped springs can overshoot.
    fn lerp(self, other: Self, t: f32) -> Self;

    /// Returns the maximum absolute distance across components.
    fn max_distance(self, other: Self) -> f32;
}

impl Lerp for f32 {
    #[inline]
    fn lerp(self, other: Self, t: f32) -> Self {
        self + (other - self) * t
    }

    #[inline]
    fn max_distance(self, other: Self) -> f32 {
        (self - other).abs()
    }
}

impl Lerp for (f32, f32) {
    #[inline]
    fn lerp(self, other: Self, t: f32) -> Self {
        (self.0.lerp(other.0, t), self.1.lerp(other.1, t))
    }

    #[inline]
    fn max_distance(self, other: Self) -> f32 {
        self.0
            .max_distance(other.0)
            .max(self.1.max_distance(other.1))
    }
}

impl Lerp for [f32; 4] {
    #[inline]
    fn lerp(self, other: Self, t: f32) -> Self {
        [
            self[0].lerp(other[0], t),
            self[1].lerp(other[1], t),
            self[2].lerp(other[2], t),
            self[3].lerp(other[3], t),
        ]
    }

    #[inline]
    fn max_distance(self, other: Self) -> f32 {
        self[0]
            .max_distance(other[0])
            .max(self[1].max_distance(other[1]))
            .max(self[2].max_distance(other[2]))
            .max(self[3].max_distance(other[3]))
    }
}

#[derive(Clone, Copy, Debug)]
enum ActiveAnimation {
    Spring {
        state: SpringState,
        spec: SpringSpec,
    },
    Tween {
        elapsed_secs: f32,
        spec: TweenSpec,
    },
}

/// Stateful animatable value driven by either a [`SpringSpec`] or a [`TweenSpec`].
#[derive(Clone, Copy, Debug)]
pub struct Animatable<T: Lerp> {
    start: T,
    current: T,
    target: T,
    active: Option<ActiveAnimation>,
}

impl<T: Lerp> Animatable<T> {
    /// Creates an idle animatable positioned at `initial`.
    #[inline]
    pub const fn new(initial: T) -> Self {
        Self {
            start: initial,
            current: initial,
            target: initial,
            active: None,
        }
    }

    /// Returns the current interpolated value.
    #[inline]
    pub const fn get(&self) -> T {
        self.current
    }

    /// Returns the target value the animatable is resting at or moving toward.
    #[inline]
    pub const fn target(&self) -> T {
        self.target
    }

    /// Returns `true` when an active spring or tween is still progressing.
    #[inline]
    pub const fn is_running(&self) -> bool {
        self.active.is_some()
    }

    /// Immediately cancels any running animation and jumps to `value`.
    #[inline]
    pub fn snap_to(&mut self, value: T) {
        self.start = value;
        self.current = value;
        self.target = value;
        self.active = None;
    }

    /// Animates from the current value to `target` using a spring specification.
    pub fn animate_to(&mut self, target: T, spec: SpringSpec) {
        if self.target == target && matches!(self.active, Some(ActiveAnimation::Spring { .. })) {
            return;
        }
        if self.current.max_distance(target) <= spec.visibility_threshold {
            self.snap_to(target);
            return;
        }

        self.start = self.current;
        self.target = target;
        self.active = Some(ActiveAnimation::Spring {
            state: SpringState::with_target(0.0, 1.0),
            spec,
        });
    }

    /// Animates from the current value to `target` using a time-based tween.
    pub fn animate_with_tween(&mut self, target: T, spec: TweenSpec) {
        if spec.total_duration_secs() <= 0.0 || self.current == target {
            self.snap_to(target);
            return;
        }

        self.start = self.current;
        self.target = target;
        self.active = Some(ActiveAnimation::Tween {
            elapsed_secs: 0.0,
            spec,
        });
    }

    /// Advances the active animation by `dt` seconds.
    ///
    /// Returns `true` while still running, or `false` when idle/settled.
    pub fn tick(&mut self, dt: f32) -> bool {
        let Some(active) = &mut self.active else {
            return false;
        };

        match active {
            ActiveAnimation::Spring { state, spec } => {
                let running = state.step(*spec, dt);
                if running {
                    self.current = self.start.lerp(self.target, state.value);
                    true
                } else {
                    self.current = self.target;
                    self.start = self.target;
                    self.active = None;
                    false
                }
            }
            ActiveAnimation::Tween { elapsed_secs, spec } => {
                if dt.is_finite() && dt > 0.0 {
                    *elapsed_secs += dt;
                }
                let progress = spec.progress(*elapsed_secs);
                if spec.is_finished(*elapsed_secs) {
                    self.current = self.target;
                    self.start = self.target;
                    self.active = None;
                    false
                } else {
                    self.current = self.start.lerp(self.target, progress);
                    true
                }
            }
        }
    }
}

/// Lifecycle state for animated mount/unmount or show/hide transitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AnimatedVisibilityState {
    /// Fully hidden and safe to unmount from the tree.
    #[default]
    Hidden,
    /// Transitioning from hidden to visible.
    Entering,
    /// Fully visible and settled.
    Visible,
    /// Transitioning from visible to hidden (keep mounted until settled).
    Exiting,
}

impl AnimatedVisibilityState {
    /// Returns `true` when content should remain mounted in the UI tree.
    #[inline]
    pub const fn is_mounted(self) -> bool {
        !matches!(self, Self::Hidden)
    }

    /// Returns `true` while an enter or exit transition is in flight.
    #[inline]
    pub const fn is_transitioning(self) -> bool {
        matches!(self, Self::Entering | Self::Exiting)
    }

    /// Returns `true` when the target visibility is visible (`Entering` or `Visible`).
    #[inline]
    pub const fn is_target_visible(self) -> bool {
        matches!(self, Self::Entering | Self::Visible)
    }

    /// Transitions the state machine toward the requested visibility target.
    #[inline]
    pub fn set_target(&mut self, visible: bool) {
        *self = match (*self, visible) {
            (Self::Visible, true) | (Self::Entering, true) => *self,
            (Self::Hidden, false) | (Self::Exiting, false) => *self,
            (_, true) => Self::Entering,
            (_, false) => Self::Exiting,
        };
    }

    /// Commits a finished transition (`Entering -> Visible`, `Exiting -> Hidden`).
    #[inline]
    pub fn mark_settled(&mut self) {
        *self = match *self {
            Self::Entering => Self::Visible,
            Self::Exiting => Self::Hidden,
            other => other,
        };
    }
}

/// Stable identifier for a spring registered inside an [`AnimationClock`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AnimationId(pub u64);

#[derive(Clone, Copy, Debug)]
struct SpringEntry {
    id: AnimationId,
    state: SpringState,
    spec: SpringSpec,
    active: bool,
}

/// Idle-aware animation clock coordinating registered springs for zero-wakeup idle scheduling.
///
/// Steady-state `tick` calls perform zero heap allocations and bail out immediately when idle.
#[derive(Clone, Debug, Default)]
pub struct AnimationClock {
    elapsed_secs: f64,
    next_id: u64,
    active_count: usize,
    springs: Vec<SpringEntry>,
}

impl AnimationClock {
    /// Creates an empty, idle animation clock.
    #[inline]
    pub const fn new() -> Self {
        Self {
            elapsed_secs: 0.0,
            next_id: 1,
            active_count: 0,
            springs: Vec::new(),
        }
    }

    /// Total elapsed time accumulated via [`Self::tick`], in seconds.
    #[inline]
    pub const fn elapsed_secs(&self) -> f64 {
        self.elapsed_secs
    }

    /// Returns `true` if at least one animation is currently active and requires another frame.
    #[inline]
    pub const fn has_active(&self) -> bool {
        self.active_count > 0
    }

    /// Returns the number of currently active (unsettled) animations.
    #[inline]
    pub const fn active_count(&self) -> usize {
        self.active_count
    }

    /// Registers a new spring starting at rest at `initial`.
    pub fn spawn_spring(&mut self, initial: f32, spec: SpringSpec) -> AnimationId {
        let id = AnimationId(self.next_id);
        self.next_id += 1;
        self.springs.push(SpringEntry {
            id,
            state: SpringState::new(initial),
            spec,
            active: false,
        });
        id
    }

    /// Sets the target for a registered spring and marks it active if not already settled.
    pub fn set_spring_target(&mut self, id: AnimationId, target: f32) -> bool {
        let Some(entry) = self.springs.iter_mut().find(|e| e.id == id) else {
            return false;
        };
        entry.state.set_target(target);
        let should_be_active = !entry.state.is_settled(entry.spec);
        if should_be_active && !entry.active {
            entry.active = true;
            self.active_count += 1;
        } else if !should_be_active && entry.active {
            entry.state.snap_to(target);
            entry.active = false;
            self.active_count -= 1;
        }
        true
    }

    /// Immediately snaps a registered spring to `value` and marks it settled.
    pub fn snap_spring(&mut self, id: AnimationId, value: f32) -> bool {
        let Some(entry) = self.springs.iter_mut().find(|e| e.id == id) else {
            return false;
        };
        entry.state.snap_to(value);
        if entry.active {
            entry.active = false;
            self.active_count -= 1;
        }
        true
    }

    /// Reads the current value of a registered spring.
    #[inline]
    pub fn spring_value(&self, id: AnimationId) -> Option<f32> {
        self.springs
            .iter()
            .find(|e| e.id == id)
            .map(|e| e.state.value)
    }

    /// Removes a registered spring from the clock.
    pub fn remove(&mut self, id: AnimationId) -> bool {
        let Some(pos) = self.springs.iter().position(|e| e.id == id) else {
            return false;
        };
        let removed = self.springs.swap_remove(pos);
        if removed.active {
            self.active_count -= 1;
        }
        true
    }

    /// Clears all registered springs and resets active count to zero.
    pub fn clear(&mut self) {
        self.springs.clear();
        self.active_count = 0;
    }

    /// Advances active springs by `dt` seconds.
    ///
    /// Returns `true` if any animation remains active (requiring another wakeup),
    /// or `false` when completely idle.
    pub fn tick(&mut self, dt: f32) -> bool {
        if self.active_count == 0 {
            return false;
        }
        if dt.is_finite() && dt > 0.0 {
            self.elapsed_secs += f64::from(dt);
        }

        let mut still_active = 0usize;
        for entry in &mut self.springs {
            if !entry.active {
                continue;
            }
            if entry.state.step(entry.spec, dt) {
                still_active += 1;
            } else {
                entry.active = false;
            }
        }
        self.active_count = still_active;
        still_active > 0
    }
}
