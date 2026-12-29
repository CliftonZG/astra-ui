//! High-performance 2D particle engine and force-field simulator rendered on [`DrawCtx`].
//!
//! Supports deterministic PRNG emission, multiple emitter geometries (Point, Line,
//! Ring, RectArea), composable [`ForceField`]s (Gravity, Wind, Vortex, Attractor,
//! Drag), color/size-over-lifetime interpolation, and multiple particle shapes.

use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::{FillRule, VectorPath};
use astra_style_layout::Color;

/// Visual geometry of a rendered particle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParticleShape {
    #[default]
    Circle,
    Spark,
    ConfettiRect,
    Ring,
    Star,
    SmokePuff,
}

/// Spatial region from which new particles spawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EmitterShape {
    Point,
    Line { half_width: f32 },
    Ring { radius: f32 },
    RectArea { width: f32, height: f32 },
}

/// Physical force field applied to active particles every tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ForceField {
    Gravity { ax: f32, ay: f32 },
    Wind { ax: f32, ay: f32, gust_freq: f32 },
    Attractor { x: f32, y: f32, strength: f32, min_dist: f32 },
    Vortex { x: f32, y: f32, swirl: f32, pull: f32 },
    Drag { coefficient: f32 },
}

/// Single simulated particle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub age: f32,
    pub lifetime: f32,
    pub size_start: f32,
    pub size_end: f32,
    pub rotation: f32,
    pub angular_vel: f32,
    pub color_start: Color,
    pub color_end: Color,
    pub shape: ParticleShape,
}

impl Particle {
    #[must_use]
    pub fn life_ratio(&self) -> f32 {
        if self.lifetime <= f32::EPSILON {
            1.0
        } else {
            (self.age / self.lifetime).clamp(0.0, 1.0)
        }
    }

    #[must_use]
    pub fn current_size(&self) -> f32 {
        let t = self.life_ratio();
        self.size_start + (self.size_end - self.size_start) * t
    }

    #[must_use]
    pub fn current_color(&self) -> Color {
        let t = self.life_ratio();
        Color::rgba(
            self.color_start.r + (self.color_end.r - self.color_start.r) * t,
            self.color_start.g + (self.color_end.g - self.color_start.g) * t,
            self.color_start.b + (self.color_end.b - self.color_start.b) * t,
            self.color_start.a + (self.color_end.a - self.color_start.a) * t,
        )
    }
}

/// Configuration for a particle emitter.
#[derive(Debug, Clone)]
pub struct EmitterConfig {
    pub x: f32,
    pub y: f32,
    pub shape: EmitterShape,
    pub particle_shape: ParticleShape,
    /// Continuous spawn rate in particles per second.
    pub rate_per_sec: f32,
    pub max_particles: usize,
    pub speed_min: f32,
    pub speed_max: f32,
    /// Emission cone angle in radians (`angle_min..=angle_max`).
    pub angle_min: f32,
    pub angle_max: f32,
    pub life_min: f32,
    pub life_max: f32,
    pub size_start: f32,
    pub size_end: f32,
    pub spin_max: f32,
    pub palette: Vec<(Color, Color)>,
    pub forces: Vec<ForceField>,
}

impl Default for EmitterConfig {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            shape: EmitterShape::Point,
            particle_shape: ParticleShape::Circle,
            rate_per_sec: 40.0,
            max_particles: 400,
            speed_min: 40.0,
            speed_max: 140.0,
            angle_min: 0.0,
            angle_max: std::f32::consts::TAU,
            life_min: 0.6,
            life_max: 1.6,
            size_start: 5.0,
            size_end: 1.0,
            spin_max: 4.0,
            palette: vec![(
                Color::rgba(0.35, 0.72, 1.0, 1.0),
                Color::rgba(0.35, 0.72, 1.0, 0.0),
            )],
            forces: vec![ForceField::Drag { coefficient: 0.98 }],
        }
    }
}

/// Stateful deterministic 2D particle system.
#[derive(Debug, Clone)]
pub struct ParticleSystem {
    pub config: EmitterConfig,
    pub particles: Vec<Particle>,
    pub emitting: bool,
    pub elapsed: f32,
    spawn_accum: f32,
    rng_state: u64,
}

impl ParticleSystem {
    #[must_use]
    pub fn new(config: EmitterConfig, seed: u64) -> Self {
        Self {
            config,
            particles: Vec::new(),
            emitting: true,
            elapsed: 0.0,
            spawn_accum: 0.0,
            rng_state: seed.max(1),
        }
    }

    fn next_f32(&mut self) -> f32 {
        // Xorshift64* for deterministic, allocation-free randomness
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        let v = x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40;
        (v as f32) / ((1u32 << 24) as f32)
    }

    fn rand_range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }

    /// Emits `count` particles immediately (ideal for confetti, clicks, explosions).
    pub fn emit_burst(&mut self, count: usize) {
        let cap = self.config.max_particles.saturating_sub(self.particles.len());
        for _ in 0..count.min(cap) {
            self.spawn_one();
        }
    }

    fn spawn_one(&mut self) {
        let (ox, oy) = match self.config.shape {
            EmitterShape::Point => (0.0, 0.0),
            EmitterShape::Line { half_width } => (self.rand_range(-half_width, half_width), 0.0),
            EmitterShape::Ring { radius } => {
                let a = self.rand_range(0.0, std::f32::consts::TAU);
                (radius * a.cos(), radius * a.sin())
            }
            EmitterShape::RectArea { width, height } => (
                self.rand_range(-width * 0.5, width * 0.5),
                self.rand_range(-height * 0.5, height * 0.5),
            ),
        };
        let angle = self.rand_range(self.config.angle_min, self.config.angle_max);
        let speed = self.rand_range(self.config.speed_min, self.config.speed_max);
        let lifetime = self.rand_range(self.config.life_min, self.config.life_max).max(0.05);
        let spin = self.rand_range(-self.config.spin_max, self.config.spin_max);
        let rot = self.rand_range(0.0, std::f32::consts::TAU);
        let (color_start, color_end) = if self.config.palette.is_empty() {
            (Color::rgba(1.0, 1.0, 1.0, 1.0), Color::rgba(1.0, 1.0, 1.0, 0.0))
        } else {
            let idx = ((self.next_f32() * self.config.palette.len() as f32) as usize)
                .min(self.config.palette.len() - 1);
            self.config.palette[idx]
        };

        self.particles.push(Particle {
            x: self.config.x + ox,
            y: self.config.y + oy,
            vx: angle.cos() * speed,
            vy: angle.sin() * speed,
            age: 0.0,
            lifetime,
            size_start: self.config.size_start,
            size_end: self.config.size_end,
            rotation: rot,
            angular_vel: spin,
            color_start,
            color_end,
            shape: self.config.particle_shape,
        });
    }

    /// Advances all particles and force fields by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        self.elapsed += dt;

        if self.emitting && self.config.rate_per_sec > 0.0 {
            self.spawn_accum += self.config.rate_per_sec * dt;
            let count = self.spawn_accum.floor() as usize;
            self.spawn_accum -= count as f32;
            self.emit_burst(count);
        }

        let elapsed = self.elapsed;
        let forces = &self.config.forces;
        for p in &mut self.particles {
            p.age += dt;
            for f in forces {
                match *f {
                    ForceField::Gravity { ax, ay } => {
                        p.vx += ax * dt;
                        p.vy += ay * dt;
                    }
                    ForceField::Wind { ax, ay, gust_freq } => {
                        let gust = 0.65 + 0.35 * (elapsed * gust_freq + p.y * 0.03).sin();
                        p.vx += ax * gust * dt;
                        p.vy += ay * gust * dt;
                    }
                    ForceField::Attractor { x, y, strength, min_dist } => {
                        let dx = x - p.x;
                        let dy = y - p.y;
                        let dist = (dx * dx + dy * dy).sqrt().max(min_dist.max(4.0));
                        let accel = strength / (dist * dist);
                        p.vx += (dx / dist) * accel * dt;
                        p.vy += (dy / dist) * accel * dt;
                    }
                    ForceField::Vortex { x, y, swirl, pull } => {
                        let dx = p.x - x;
                        let dy = p.y - y;
                        let dist = (dx * dx + dy * dy).sqrt().max(8.0);
                        p.vx += ((-dy / dist) * swirl - (dx / dist) * pull) * dt;
                        p.vy += ((dx / dist) * swirl - (dy / dist) * pull) * dt;
                    }
                    ForceField::Drag { coefficient } => {
                        let damp = coefficient.clamp(0.0, 1.0).powf(dt * 60.0);
                        p.vx *= damp;
                        p.vy *= damp;
                    }
                }
            }
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.rotation += p.angular_vel * dt;
        }
        self.particles.retain(|p| p.age < p.lifetime);
    }

    /// Renders all live particles onto a [`DrawCtx`].
    pub fn paint(&self, ctx: &mut DrawCtx<'_>) {
        for p in &self.particles {
            let size = p.current_size().max(0.5);
            let color = p.current_color();
            if color.a <= 0.005 {
                continue;
            }
            match p.shape {
                ParticleShape::Circle | ParticleShape::SmokePuff => {
                    ctx.circle(p.x, p.y, size, color);
                }
                ParticleShape::Spark => {
                    let tail_x = p.x - p.vx * 0.035;
                    let tail_y = p.y - p.vy * 0.035;
                    ctx.line(tail_x, tail_y, p.x, p.y, (size * 0.6).max(1.0), color);
                }
                ParticleShape::ConfettiRect => {
                    let (c, s) = (p.rotation.cos(), p.rotation.sin());
                    let hw = size;
                    let hh = size * 0.55;
                    let mut path = VectorPath::new();
                    let corners = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
                    for (i, &(lx, ly)) in corners.iter().enumerate() {
                        let rx = p.x + lx * c - ly * s;
                        let ry = p.y + lx * s + ly * c;
                        if i == 0 { path.move_to(rx, ry); } else { path.line_to(rx, ry); }
                    }
                    path.close();
                    ctx.path_fill(&path, FillRule::NonZero, color);
                }
                ParticleShape::Ring => {
                    let mut path = VectorPath::new();
                    let segs = 12;
                    for i in 0..=segs {
                        let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                        let rx = p.x + size * a.cos();
                        let ry = p.y + size * a.sin();
                        if i == 0 { path.move_to(rx, ry); } else { path.line_to(rx, ry); }
                    }
                    ctx.path_stroke(&path, 1.5, color);
                }
                ParticleShape::Star => {
                    let mut path = VectorPath::new();
                    for i in 0..8 {
                        let r = if i % 2 == 0 { size } else { size * 0.38 };
                        let a = p.rotation + (i as f32) * std::f32::consts::FRAC_PI_4;
                        let rx = p.x + r * a.cos();
                        let ry = p.y + r * a.sin();
                        if i == 0 { path.move_to(rx, ry); } else { path.line_to(rx, ry); }
                    }
                    path.close();
                    ctx.path_fill(&path, FillRule::NonZero, color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{DisplayList, Rect};

    #[test]
    fn particle_system_burst_physics_and_paint() {
        let mut cfg = EmitterConfig {
            x: 120.0,
            y: 80.0,
            particle_shape: ParticleShape::ConfettiRect,
            ..Default::default()
        };
        cfg.forces.push(ForceField::Gravity { ax: 0.0, ay: 180.0 });
        let mut sys = ParticleSystem::new(cfg, 42);
        sys.emitting = false;
        sys.emit_burst(24);
        assert_eq!(sys.particles.len(), 24);

        let y_before = sys.particles[0].y;
        sys.step(0.05);
        assert_ne!(sys.particles[0].y, y_before);

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 400.0, 300.0), &mut dl, None);
            sys.paint(&mut ctx);
        }
        assert!(!dl.is_empty());
    }
}
