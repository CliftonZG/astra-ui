//! Opt-in declarative motion helpers backed by `astra_animation`.

use crate::prelude::*;

/// Computes eased opacity (`0.0..=1.0`) for a staggered mount reveal item.
#[must_use]
pub fn stagger_opacity(elapsed_secs: f32, index: usize, delay_step_secs: f32, duration_secs: f32) -> f32 {
    let start = (index as f32) * delay_step_secs.max(0.0);
    let dur = duration_secs.max(0.001);
    let t = ((elapsed_secs - start) / dur).clamp(0.0, 1.0);
    CubicBezier::EASE_IN_OUT.sample(t)
}

/// Fades a view in over `duration_secs` after `delay_secs` using `CubicBezier::EASE_IN_OUT`.
pub fn fade_in(view: impl View, elapsed_secs: f32, delay_secs: f32, duration_secs: f32) -> impl View {
    let dur = duration_secs.max(0.001);
    let t = ((elapsed_secs - delay_secs.max(0.0)) / dur).clamp(0.0, 1.0);
    view.opacity(CubicBezier::EASE_IN_OUT.sample(t))
}

/// Applies a staggered fade-in reveal using an [`StaggerConfig`] from `astra_animation`.
pub fn stagger_reveal(
    view: impl View,
    elapsed_secs: f32,
    index: usize,
    cfg: &StaggerConfig,
) -> impl View {
    let delay = cfg.delay_for(index);
    fade_in(view, elapsed_secs, delay, 0.35)
}
