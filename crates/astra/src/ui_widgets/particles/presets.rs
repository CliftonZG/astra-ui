//! Ready-to-use particle presets (Confetti, Fireworks, Sparkle, Snow, Rain,
//! Embers, Magic Aura) and non-particle visual effects (Shockwave rings,
//! Pointer/Motion Trail Ribbons, Glow Halos, and Screen Shake).

use super::emitter::{EmitterConfig, EmitterShape, ForceField, ParticleShape, ParticleSystem};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::VectorPath;
use astra_style_layout::Color;

/// Built-in high-impact UI & creative particle presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticlePreset {
    Confetti,
    Firework,
    SparkleTrail,
    Snow,
    Rain,
    EmberFire,
    MagicAura,
}

impl ParticlePreset {
    /// Builds a tuned [`ParticleSystem`] positioned at `(x, y)`.
    #[must_use]
    pub fn build(self, x: f32, y: f32, seed: u64) -> ParticleSystem {
        let cfg = match self {
            Self::Confetti => EmitterConfig {
                x,
                y,
                shape: EmitterShape::Line { half_width: 60.0 },
                particle_shape: ParticleShape::ConfettiRect,
                rate_per_sec: 0.0,
                max_particles: 250,
                speed_min: 140.0,
                speed_max: 320.0,
                angle_min: -std::f32::consts::FRAC_PI_2 - 0.55,
                angle_max: -std::f32::consts::FRAC_PI_2 + 0.55,
                life_min: 1.4,
                life_max: 2.6,
                size_start: 6.5,
                size_end: 5.5,
                spin_max: 9.0,
                palette: vec![
                    (Color::rgba(0.98, 0.32, 0.42, 1.0), Color::rgba(0.98, 0.32, 0.42, 0.0)),
                    (Color::rgba(0.24, 0.72, 0.98, 1.0), Color::rgba(0.24, 0.72, 0.98, 0.0)),
                    (Color::rgba(0.98, 0.80, 0.22, 1.0), Color::rgba(0.98, 0.80, 0.22, 0.0)),
                    (Color::rgba(0.32, 0.86, 0.54, 1.0), Color::rgba(0.32, 0.86, 0.54, 0.0)),
                ],
                forces: vec![
                    ForceField::Gravity { ax: 0.0, ay: 320.0 },
                    ForceField::Wind { ax: 24.0, ay: 0.0, gust_freq: 2.5 },
                    ForceField::Drag { coefficient: 0.97 },
                ],
            },
            Self::Firework => EmitterConfig {
                x,
                y,
                shape: EmitterShape::Point,
                particle_shape: ParticleShape::Spark,
                rate_per_sec: 0.0,
                max_particles: 180,
                speed_min: 80.0,
                speed_max: 260.0,
                angle_min: 0.0,
                angle_max: std::f32::consts::TAU,
                life_min: 0.7,
                life_max: 1.5,
                size_start: 3.5,
                size_end: 0.8,
                spin_max: 0.0,
                palette: vec![
                    (Color::rgba(1.0, 0.92, 0.45, 1.0), Color::rgba(1.0, 0.35, 0.12, 0.0)),
                    (Color::rgba(0.75, 0.55, 1.0, 1.0), Color::rgba(0.35, 0.20, 0.95, 0.0)),
                ],
                forces: vec![
                    ForceField::Gravity { ax: 0.0, ay: 140.0 },
                    ForceField::Drag { coefficient: 0.95 },
                ],
            },
            Self::SparkleTrail => EmitterConfig {
                x,
                y,
                shape: EmitterShape::Ring { radius: 8.0 },
                particle_shape: ParticleShape::Star,
                rate_per_sec: 32.0,
                max_particles: 120,
                speed_min: 12.0,
                speed_max: 45.0,
                angle_min: 0.0,
                angle_max: std::f32::consts::TAU,
                life_min: 0.35,
                life_max: 0.9,
                size_start: 5.5,
                size_end: 0.5,
                spin_max: 5.0,
                palette: vec![(
                    Color::rgba(1.0, 0.96, 0.65, 1.0),
                    Color::rgba(0.65, 0.82, 1.0, 0.0),
                )],
                forces: vec![ForceField::Drag { coefficient: 0.94 }],
            },
            Self::Snow => EmitterConfig {
                x,
                y,
                shape: EmitterShape::Line { half_width: 300.0 },
                particle_shape: ParticleShape::Circle,
                rate_per_sec: 28.0,
                max_particles: 300,
                speed_min: 18.0,
                speed_max: 48.0,
                angle_min: std::f32::consts::FRAC_PI_2 - 0.25,
                angle_max: std::f32::consts::FRAC_PI_2 + 0.25,
                life_min: 3.0,
                life_max: 6.0,
                size_start: 3.5,
                size_end: 2.0,
                spin_max: 0.0,
                palette: vec![(
                    Color::rgba(0.95, 0.98, 1.0, 0.9),
                    Color::rgba(0.95, 0.98, 1.0, 0.0),
                )],
                forces: vec![ForceField::Wind { ax: 16.0, ay: 0.0, gust_freq: 1.2 }],
            },
            Self::Rain => EmitterConfig {
                x,
                y,
                shape: EmitterShape::Line { half_width: 320.0 },
                particle_shape: ParticleShape::Spark,
                rate_per_sec: 90.0,
                max_particles: 400,
                speed_min: 380.0,
                speed_max: 520.0,
                angle_min: std::f32::consts::FRAC_PI_2 + 0.12,
                angle_max: std::f32::consts::FRAC_PI_2 + 0.18,
                life_min: 0.6,
                life_max: 1.2,
                size_start: 2.0,
                size_end: 1.5,
                spin_max: 0.0,
                palette: vec![(
                    Color::rgba(0.65, 0.82, 0.98, 0.72),
                    Color::rgba(0.65, 0.82, 0.98, 0.0),
                )],
                forces: vec![],
            },
            Self::EmberFire => EmitterConfig {
                x,
                y,
                shape: EmitterShape::Line { half_width: 28.0 },
                particle_shape: ParticleShape::Circle,
                rate_per_sec: 48.0,
                max_particles: 220,
                speed_min: 30.0,
                speed_max: 95.0,
                angle_min: -std::f32::consts::FRAC_PI_2 - 0.35,
                angle_max: -std::f32::consts::FRAC_PI_2 + 0.35,
                life_min: 0.6,
                life_max: 1.5,
                size_start: 6.0,
                size_end: 0.8,
                spin_max: 0.0,
                palette: vec![
                    (Color::rgba(1.0, 0.68, 0.16, 0.95), Color::rgba(0.92, 0.18, 0.08, 0.0)),
                    (Color::rgba(1.0, 0.92, 0.42, 0.95), Color::rgba(0.95, 0.38, 0.10, 0.0)),
                ],
                forces: vec![
                    ForceField::Wind { ax: 14.0, ay: -35.0, gust_freq: 4.0 },
                    ForceField::Drag { coefficient: 0.97 },
                ],
            },
            Self::MagicAura => EmitterConfig {
                x,
                y,
                shape: EmitterShape::Ring { radius: 48.0 },
                particle_shape: ParticleShape::Star,
                rate_per_sec: 36.0,
                max_particles: 160,
                speed_min: 10.0,
                speed_max: 30.0,
                angle_min: 0.0,
                angle_max: std::f32::consts::TAU,
                life_min: 1.0,
                life_max: 2.0,
                size_start: 4.5,
                size_end: 1.0,
                spin_max: 6.0,
                palette: vec![(
                    Color::rgba(0.68, 0.45, 1.0, 0.95),
                    Color::rgba(0.24, 0.88, 0.95, 0.0),
                )],
                forces: vec![ForceField::Vortex { x, y, swirl: 85.0, pull: 12.0 }],
            },
        };
        ParticleSystem::new(cfg, seed)
    }
}

/// Expanding shockwave / tap-ripple ring effect.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShockwaveEffect {
    pub x: f32,
    pub y: f32,
    pub start_radius: f32,
    pub end_radius: f32,
    pub age: f32,
    pub duration: f32,
    pub color: Color,
}

impl ShockwaveEffect {
    pub fn step(&mut self, dt: f32) {
        self.age += dt.max(0.0);
    }

    #[must_use]
    pub fn is_alive(&self) -> bool {
        self.age < self.duration
    }

    pub fn paint(&self, ctx: &mut DrawCtx<'_>) {
        if !self.is_alive() {
            return;
        }
        let t = (self.age / self.duration.max(f32::EPSILON)).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t).powi(3);
        let r = self.start_radius + (self.end_radius - self.start_radius) * ease;
        let alpha = self.color.a * (1.0 - t);
        let mut path = VectorPath::new();
        let segs = 24;
        for i in 0..=segs {
            let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
            let px = self.x + r * a.cos();
            let py = self.y + r * a.sin();
            if i == 0 { path.move_to(px, py); } else { path.line_to(px, py); }
        }
        ctx.path_stroke(
            &path,
            (4.0 * (1.0 - t * 0.65)).max(1.0),
            Color::rgba(self.color.r, self.color.g, self.color.b, alpha),
        );
    }
}

/// Fading pointer/motion trail ribbon (for stylus gestures, sliders, or magic wands).
#[derive(Debug, Clone)]
pub struct TrailRibbonEffect {
    pub points: Vec<(f32, f32, f32)>, // (x, y, age)
    pub max_age: f32,
    pub base_width: f32,
    pub color: Color,
}

impl TrailRibbonEffect {
    #[must_use]
    pub fn new(max_age: f32, base_width: f32, color: Color) -> Self {
        Self { points: Vec::new(), max_age: max_age.max(0.05), base_width, color }
    }

    pub fn push_point(&mut self, x: f32, y: f32) {
        self.points.push((x, y, 0.0));
    }

    pub fn step(&mut self, dt: f32) {
        let dt = dt.max(0.0);
        for p in &mut self.points {
            p.2 += dt;
        }
        self.points.retain(|p| p.2 < self.max_age);
    }

    pub fn paint(&self, ctx: &mut DrawCtx<'_>) {
        for seg in self.points.windows(2) {
            let t = 1.0 - (seg[1].2 / self.max_age).clamp(0.0, 1.0);
            ctx.line(
                seg[0].0,
                seg[0].1,
                seg[1].0,
                seg[1].1,
                (self.base_width * t).max(0.8),
                Color::rgba(self.color.r, self.color.g, self.color.b, self.color.a * t),
            );
        }
    }
}

/// Damped spring/trauma screen-shake generator for tactile feedback & games.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScreenShake {
    pub trauma: f32,
    pub decay_per_sec: f32,
    pub max_offset: f32,
    pub time: f32,
}

impl ScreenShake {
    #[must_use]
    pub const fn new(max_offset: f32) -> Self {
        Self { trauma: 0.0, decay_per_sec: 1.8, max_offset, time: 0.0 }
    }

    pub fn add_trauma(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).clamp(0.0, 1.0);
    }

    pub fn step(&mut self, dt: f32) -> (f32, f32) {
        self.time += dt.max(0.0);
        self.trauma = (self.trauma - self.decay_per_sec * dt.max(0.0)).max(0.0);
        let mag = self.trauma * self.trauma * self.max_offset;
        (
            mag * (self.time * 43.0).sin(),
            mag * (self.time * 57.0 + 1.3).cos(),
        )
    }
}

/// Paints a soft multi-layered concentric glow halo onto [`DrawCtx`].
pub fn paint_glow_halo(ctx: &mut DrawCtx<'_>, x: f32, y: f32, radius: f32, color: Color) {
    for (scale, alpha) in [(1.0, 0.08), (0.68, 0.16), (0.42, 0.30), (0.22, 0.60)] {
        ctx.circle(
            x,
            y,
            radius * scale,
            Color::rgba(color.r, color.g, color.b, color.a * alpha),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{DisplayList, Rect};

    #[test]
    fn presets_shockwave_trail_halo_and_screen_shake() {
        let mut confetti = ParticlePreset::Confetti.build(200.0, 100.0, 7);
        confetti.emit_burst(30);
        confetti.step(0.05);
        assert!(!confetti.particles.is_empty());

        let mut wave = ShockwaveEffect {
            x: 150.0,
            y: 120.0,
            start_radius: 6.0,
            end_radius: 80.0,
            age: 0.0,
            duration: 0.5,
            color: Color::rgba(0.3, 0.7, 1.0, 0.9),
        };
        wave.step(0.15);
        assert!(wave.is_alive());

        let mut trail = TrailRibbonEffect::new(0.4, 5.0, Color::rgba(0.9, 0.4, 1.0, 1.0));
        trail.push_point(10.0, 10.0);
        trail.push_point(40.0, 25.0);
        trail.step(0.05);

        let mut shake = ScreenShake::new(14.0);
        shake.add_trauma(0.8);
        let (dx, dy) = shake.step(0.016);
        assert!(dx.abs() + dy.abs() > 0.0);

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 400.0, 300.0), &mut dl, None);
            confetti.paint(&mut ctx);
            wave.paint(&mut ctx);
            trail.paint(&mut ctx);
            paint_glow_halo(&mut ctx, 100.0, 100.0, 48.0, Color::rgba(0.4, 0.8, 1.0, 1.0));
        }
        assert!(!dl.is_empty());
    }
}
