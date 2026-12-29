//! Shared color, unit parsing, and frame-animation helpers for `painter` submodules.

use astra_render::ColorRgba;
use astra_style_layout::Color;
use std::cell::Cell;

thread_local! {
    static PAINT_ANIM_PHASE: Cell<f32> = const { Cell::new(0.0) };
    static PAINT_REDUCED_MOTION: Cell<bool> = const { Cell::new(false) };
}

/// Sets the active frame time (in seconds) and reduced-motion flag used by indeterminate
/// `CircularProgress`, `ProgressBar`, and `Skeleton` shimmer painters.
pub fn set_paint_animation_phase(secs: f32, reduced_motion: bool) {
    let t = if secs.is_finite() { secs.max(0.0) } else { 0.0 };
    PAINT_ANIM_PHASE.with(|c| c.set(t));
    PAINT_REDUCED_MOTION.with(|c| c.set(reduced_motion));
}

/// Returns `(phase_secs, reduced_motion)` for live paint-time animations.
#[must_use]
pub fn paint_animation_phase() -> (f32, bool) {
    (
        PAINT_ANIM_PHASE.with(Cell::get),
        PAINT_REDUCED_MOTION.with(Cell::get),
    )
}

pub(in crate::paint::painter) fn to_rgba(c: Color) -> ColorRgba {
    ColorRgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

pub(in crate::paint::painter) fn with_alpha(c: ColorRgba, a: f32) -> ColorRgba {
    ColorRgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a,
    }
}

/// Linearly mix `base` toward `toward` by `t` (0 = base, 1 = toward), keeping `base`'s alpha.
/// Used where a tone must contrast with the surface it sits on (e.g. an off switch track).
pub(in crate::paint::painter) fn blend(base: ColorRgba, toward: ColorRgba, t: f32) -> ColorRgba {
    let t = t.clamp(0.0, 1.0);
    ColorRgba {
        r: base.r + (toward.r - base.r) * t,
        g: base.g + (toward.g - base.g) * t,
        b: base.b + (toward.b - base.b) * t,
        a: base.a,
    }
}

pub(in crate::paint::painter) fn parse_unit_float(raw: &str, default: f32) -> f32 {
    raw.parse::<f32>()
        .ok()
        .map_or(default, |v| v.clamp(0.0, 1.0))
}
