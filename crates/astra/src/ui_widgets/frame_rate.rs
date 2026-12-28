//! Opt-in granular FPS limiting for whole-app, per-area, and state-driven adaptive pacing.
//!
//! All APIs are non-blocking: callers query [`FrameRateGate::should_render`] or
//! [`AreaFrameBudget::should_render_area`] without sleeping or blocking UI/input loops.

use std::collections::HashMap;

/// Target frame-rate ceiling for the whole app, a named area, or a runtime state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FrameRateLimit {
    /// No artificial cap (render as fast as the display/loop allows).
    Uncapped,
    /// Cap updates to at most `fps` frames per second (clamped to `>= 0.1` Hz if finite and > 0).
    Fps(f32),
    /// Cap updates to at most once every `secs` seconds.
    IntervalSecs(f32),
    /// Only redraw when explicitly invalidated by input or data (`ControlFlow::Wait`).
    OnDemand,
}

impl FrameRateLimit {
    /// Returns the minimum interval between frames in seconds, or `None` when
    /// [`Self::Uncapped`] (0-interval) or [`Self::OnDemand`] (event-driven only).
    #[must_use]
    pub fn min_interval_secs(self) -> Option<f32> {
        match self {
            Self::Uncapped => Some(0.0),
            Self::Fps(fps) => {
                if !fps.is_finite() || fps <= 0.0 {
                    None
                } else {
                    Some(1.0 / fps.max(0.1))
                }
            }
            Self::IntervalSecs(secs) => {
                if !secs.is_finite() || secs <= 0.0 {
                    Some(0.0)
                } else {
                    Some(secs)
                }
            }
            Self::OnDemand => None,
        }
    }

    /// Returns the tighter (lower FPS / longer interval) of two limits.
    #[must_use]
    pub fn stricter(self, other: Self) -> Self {
        match (self, other) {
            (Self::OnDemand, _) | (_, Self::OnDemand) => Self::OnDemand,
            (Self::Uncapped, x) | (x, Self::Uncapped) => x,
            (a, b) => match (a.min_interval_secs(), b.min_interval_secs()) {
                (Some(ia), Some(ib)) if ib > ia => b,
                (Some(_), Some(_)) => a,
                (None, _) => a,
                (_, None) => b,
            },
        }
    }
}

/// High-level runtime state used to select adaptive FPS ceilings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameRateState {
    Interacting,
    Animating,
    Idle,
    Background,
    LowPower,
}

/// Resolution policy combining a global cap, per-state overrides, and per-area overrides.
#[derive(Debug, Clone)]
pub struct FrameRatePolicy {
    pub global_limit: FrameRateLimit,
    state_limits: HashMap<FrameRateState, FrameRateLimit>,
    area_limits: HashMap<String, FrameRateLimit>,
}

impl Default for FrameRatePolicy {
    fn default() -> Self {
        Self::adaptive_default()
    }
}

impl FrameRatePolicy {
    /// Creates a policy with only a global ceiling and no per-state or per-area overrides.
    #[must_use]
    pub fn new(global_limit: FrameRateLimit) -> Self {
        Self {
            global_limit,
            state_limits: HashMap::new(),
            area_limits: HashMap::new(),
        }
    }

    /// Balanced adaptive preset: 120 FPS interacting, 60 FPS animating, 15 FPS idle,
    /// 5 FPS background, 30 FPS low-power.
    #[must_use]
    pub fn adaptive_default() -> Self {
        let mut p = Self::new(FrameRateLimit::Fps(120.0));
        p.set_state_limit(FrameRateState::Interacting, FrameRateLimit::Fps(120.0));
        p.set_state_limit(FrameRateState::Animating, FrameRateLimit::Fps(60.0));
        p.set_state_limit(FrameRateState::Idle, FrameRateLimit::Fps(15.0));
        p.set_state_limit(FrameRateState::Background, FrameRateLimit::Fps(5.0));
        p.set_state_limit(FrameRateState::LowPower, FrameRateLimit::Fps(30.0));
        p
    }

    pub fn set_state_limit(&mut self, state: FrameRateState, limit: FrameRateLimit) {
        self.state_limits.insert(state, limit);
    }

    pub fn set_area_limit(&mut self, area_id: impl Into<String>, limit: FrameRateLimit) {
        self.area_limits.insert(area_id.into(), limit);
    }

    pub fn remove_area_limit(&mut self, area_id: &str) {
        self.area_limits.remove(area_id);
    }

    /// Resolves the effective limit by intersecting the global cap, the active state cap,
    /// and an optional area cap — whichever is strictest wins.
    #[must_use]
    pub fn effective_limit(&self, state: FrameRateState, area_id: Option<&str>) -> FrameRateLimit {
        let mut limit = self.global_limit;
        if let Some(&state_lim) = self.state_limits.get(&state) {
            limit = limit.stricter(state_lim);
        }
        if let Some(id) = area_id {
            if let Some(&area_lim) = self.area_limits.get(id) {
                limit = limit.stricter(area_lim);
            }
        }
        limit
    }
}

/// Non-blocking pacing gate tracking the last render timestamp for a single scope or area.
#[derive(Debug, Clone, Default)]
pub struct FrameRateGate {
    last_render_secs: Option<f32>,
    rendered_frames: u64,
}

impl FrameRateGate {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` and records `now_secs` when `limit` permits rendering a new frame.
    pub fn should_render(&mut self, now_secs: f32, limit: FrameRateLimit) -> bool {
        let Some(min_interval) = limit.min_interval_secs() else {
            return false;
        };
        if !now_secs.is_finite() {
            return false;
        }
        let allow = match self.last_render_secs {
            None => true,
            Some(prev) => (now_secs - prev) + 1e-6 >= min_interval,
        };
        if allow {
            self.last_render_secs = Some(now_secs);
            self.rendered_frames += 1;
        }
        allow
    }

    /// Returns seconds remaining until the next permitted frame, `Some(0.0)` when ready now,
    /// or `None` when [`FrameRateLimit::OnDemand`].
    #[must_use]
    pub fn time_until_next(&self, now_secs: f32, limit: FrameRateLimit) -> Option<f32> {
        let min_interval = limit.min_interval_secs()?;
        let Some(prev) = self.last_render_secs else {
            return Some(0.0);
        };
        Some((min_interval - (now_secs - prev)).max(0.0))
    }

    pub fn reset(&mut self) {
        self.last_render_secs = None;
    }

    #[must_use]
    pub fn rendered_frames(&self) -> u64 {
        self.rendered_frames
    }
}

/// Multi-area FPS limiter combining a [`FrameRatePolicy`] with per-area [`FrameRateGate`]s.
#[derive(Debug, Clone, Default)]
pub struct AreaFrameBudget {
    pub policy: FrameRatePolicy,
    global_gate: FrameRateGate,
    area_gates: HashMap<String, FrameRateGate>,
}

impl AreaFrameBudget {
    #[must_use]
    pub fn new(policy: FrameRatePolicy) -> Self {
        Self {
            policy,
            global_gate: FrameRateGate::new(),
            area_gates: HashMap::new(),
        }
    }

    /// Checks whether the whole frame should tick under `state`.
    pub fn should_render_frame(&mut self, now_secs: f32, state: FrameRateState) -> bool {
        let limit = self.policy.effective_limit(state, None);
        self.global_gate.should_render(now_secs, limit)
    }

    /// Checks whether a specific named area (e.g., `"sparkline"`, `"3d_view"`, `"clock"`)
    /// should redraw at `now_secs` under `state`.
    pub fn should_render_area(
        &mut self,
        area_id: &str,
        now_secs: f32,
        state: FrameRateState,
    ) -> bool {
        let limit = self.policy.effective_limit(state, Some(area_id));
        let gate = self
            .area_gates
            .entry(area_id.to_owned())
            .or_default();
        gate.should_render(now_secs, limit)
    }

    /// Returns the shortest wait duration until any tracked area or the global gate is ready.
    #[must_use]
    pub fn next_wake_secs(&self, now_secs: f32, state: FrameRateState) -> Option<f32> {
        let mut best = self
            .global_gate
            .time_until_next(now_secs, self.policy.effective_limit(state, None));
        for (id, gate) in &self.area_gates {
            let lim = self.policy.effective_limit(state, Some(id));
            if let Some(wait) = gate.time_until_next(now_secs, lim) {
                best = Some(match best {
                    Some(prev) => prev.min(wait),
                    None => wait,
                });
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_rate_limit_stricter_picks_lower_fps_or_on_demand() {
        let f120 = FrameRateLimit::Fps(120.0);
        let f30 = FrameRateLimit::Fps(30.0);
        assert_eq!(f120.stricter(f30), f30);
        assert_eq!(f30.stricter(FrameRateLimit::Uncapped), f30);
        assert_eq!(f30.stricter(FrameRateLimit::OnDemand), FrameRateLimit::OnDemand);
    }

    #[test]
    fn policy_combines_global_state_and_area_limits() {
        let mut policy = FrameRatePolicy::adaptive_default();
        policy.set_area_limit("clock", FrameRateLimit::Fps(1.0));
        policy.set_area_limit("viewport_3d", FrameRateLimit::Fps(60.0));

        assert_eq!(
            policy.effective_limit(FrameRateState::Interacting, None),
            FrameRateLimit::Fps(120.0)
        );
        assert_eq!(
            policy.effective_limit(FrameRateState::Interacting, Some("clock")),
            FrameRateLimit::Fps(1.0)
        );
        assert_eq!(
            policy.effective_limit(FrameRateState::Background, Some("viewport_3d")),
            FrameRateLimit::Fps(5.0)
        );
        assert_eq!(
            policy.effective_limit(FrameRateState::LowPower, Some("viewport_3d")),
            FrameRateLimit::Fps(30.0)
        );
    }

    #[test]
    fn gate_enforces_interval_and_tracks_wait_time() {
        let mut gate = FrameRateGate::new();
        let lim = FrameRateLimit::Fps(10.0); // 0.1s interval
        assert!(gate.should_render(0.0, lim));
        assert!(!gate.should_render(0.05, lim));
        let wait = gate.time_until_next(0.05, lim).unwrap();
        assert!((wait - 0.05).abs() < 1e-4);
        assert!(gate.should_render(0.1, lim));
        assert_eq!(gate.rendered_frames(), 2);
        assert!(!gate.should_render(10.0, FrameRateLimit::OnDemand));
    }

    #[test]
    fn area_frame_budget_throttles_areas_independently() {
        let mut policy = FrameRatePolicy::new(FrameRateLimit::Fps(60.0));
        policy.set_area_limit("clock", FrameRateLimit::Fps(1.0));
        policy.set_area_limit("sparkline", FrameRateLimit::Fps(10.0));
        let mut budget = AreaFrameBudget::new(policy);

        assert!(budget.should_render_area("clock", 0.0, FrameRateState::Interacting));
        assert!(budget.should_render_area("sparkline", 0.0, FrameRateState::Interacting));
        assert!(!budget.should_render_area("clock", 0.2, FrameRateState::Interacting));
        assert!(budget.should_render_area("sparkline", 0.2, FrameRateState::Interacting));
        assert!(budget.should_render_area("clock", 1.0, FrameRateState::Interacting));
    }
}
