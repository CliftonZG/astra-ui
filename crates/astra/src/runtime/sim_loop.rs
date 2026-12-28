//! Fixed-timestep simulation clock (`SimLoop`) for physics, DSA stepping, audio, and games.
//!
//! Decouples simulation determinism from host display refresh rate (60Hz / 120Hz / headless),
//! with built-in play/pause, single-step, speed scaling, and spiral-of-death substep clamping.

/// Deterministic fixed-timestep simulation controller.
#[derive(Debug, Clone, PartialEq)]
pub struct SimLoop {
    pub running: bool,
    pub speed: f64,
    pub fixed_dt: f64,
    pub sim_time: f64,
    pub tick_count: u64,
    pub max_substeps: u32,
    accumulator: f64,
}

impl Default for SimLoop {
    fn default() -> Self {
        Self::new(1.0 / 60.0)
    }
}

impl SimLoop {
    /// Creates a new paused-or-running loop with the given `fixed_dt` (seconds per step).
    #[must_use]
    pub fn new(fixed_dt: f64) -> Self {
        Self {
            running: true,
            speed: 1.0,
            fixed_dt: fixed_dt.clamp(1.0 / 1000.0, 1.0),
            sim_time: 0.0,
            tick_count: 0,
            max_substeps: 8,
            accumulator: 0.0,
        }
    }

    pub fn play(&mut self) {
        self.running = true;
    }

    pub fn pause(&mut self) {
        self.running = false;
    }

    pub fn toggle(&mut self) {
        self.running = !self.running;
    }

    pub fn set_speed(&mut self, speed: f64) {
        self.speed = speed.clamp(0.05, 16.0);
    }

    /// Resets elapsed simulation time, tick count, and accumulated remainder.
    pub fn reset(&mut self) {
        self.sim_time = 0.0;
        self.tick_count = 0;
        self.accumulator = 0.0;
    }

    /// Executes exactly one deterministic simulation step (useful while paused).
    pub fn step_once(&mut self, mut step_fn: impl FnMut(f64)) {
        step_fn(self.fixed_dt);
        self.sim_time += self.fixed_dt;
        self.tick_count = self.tick_count.saturating_add(1);
    }

    /// Advances the accumulator by `real_dt_secs`, runs up to `max_substeps` fixed ticks,
    /// and returns `(steps_run, interpolation_alpha)` for smooth rendering.
    pub fn advance(&mut self, real_dt_secs: f64, mut step_fn: impl FnMut(f64)) -> (u32, f32) {
        if !self.running || !real_dt_secs.is_finite() || real_dt_secs <= 0.0 {
            let alpha = (self.accumulator / self.fixed_dt).clamp(0.0, 1.0) as f32;
            return (0, alpha);
        }
        let scaled = real_dt_secs.min(0.25) * self.speed;
        self.accumulator += scaled;
        let mut steps = 0u32;
        while self.accumulator >= self.fixed_dt && steps < self.max_substeps {
            step_fn(self.fixed_dt);
            self.accumulator -= self.fixed_dt;
            self.sim_time += self.fixed_dt;
            self.tick_count = self.tick_count.saturating_add(1);
            steps += 1;
        }
        if steps == self.max_substeps && self.accumulator > self.fixed_dt {
            self.accumulator = 0.0;
        }
        let alpha = (self.accumulator / self.fixed_dt).clamp(0.0, 1.0) as f32;
        (steps, alpha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_timestep_advances_respects_pause_speed_and_step_once() {
        let mut sim = SimLoop::new(0.01);
        let mut x = 0.0;
        let (steps, _) = sim.advance(0.025, |dt| x += 10.0 * dt);
        assert_eq!(steps, 2);
        assert!((x - 0.2).abs() < 1e-9);
        assert_eq!(sim.tick_count, 2);

        sim.pause();
        let (paused_steps, _) = sim.advance(0.1, |dt| x += 10.0 * dt);
        assert_eq!(paused_steps, 0);

        sim.step_once(|dt| x += 10.0 * dt);
        assert_eq!(sim.tick_count, 3);
        assert!((x - 0.3).abs() < 1e-9);
    }
}
