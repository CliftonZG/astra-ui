//! 2D Particle Engine & Visual Effects suite rendered onto [`crate::ui_widgets::draw_ctx::DrawCtx`].

pub mod emitter;
pub mod presets;

pub use emitter::{
    EmitterConfig, EmitterShape, ForceField, Particle, ParticleShape, ParticleSystem,
};
pub use presets::{
    paint_glow_halo, ParticlePreset, ScreenShake, ShockwaveEffect, TrailRibbonEffect,
};
