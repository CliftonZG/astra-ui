#![forbid(unsafe_code)]
//! Opt-in declarative state styling (`:hover` / `:active` / `:focus-visible` / `:disabled`),
//! implicit visual transitions, and `ScrollTrigger` scroll choreography.
//!
//! All APIs are pure, zero-unsafe, and strictly opt-in with zero breaking changes to existing
//! widgets or layout pipelines.


use std::borrow::Borrow;

use crate::prelude::*;
use astra_animation::Lerp;

/// Resolved visual properties for a declarative interactive surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceVisual {
    /// Background fill color as normalized RGBA (`[r, g, b, a]` in `0.0..=1.0`).
    pub bg: [f32; 4],
    /// Border stroke color as normalized RGBA (`[r, g, b, a]` in `0.0..=1.0`).
    pub border: [f32; 4],
    /// Surface opacity in `0.0..=1.0`.
    pub opacity: f32,
    /// Visual scale factor (`1.0` is neutral).
    pub scale: f32,
}

impl SurfaceVisual {
    /// Creates a new [`SurfaceVisual`] with explicit RGBA colors, opacity, and scale.
    #[must_use]
    pub const fn new(bg: [f32; 4], border: [f32; 4], opacity: f32, scale: f32) -> Self {
        Self {
            bg,
            border,
            opacity,
            scale,
        }
    }

    /// Creates a resting [`SurfaceVisual`] seeded from a [`ThemeTokens`] palette.
    #[must_use]
    pub fn from_theme(theme: &ThemeTokens) -> Self {
        Self {
            bg: theme.surface.into(),
            border: theme.border().into(),
            opacity: 1.0,
            scale: 1.0,
        }
    }

    /// Returns a copy with an updated background RGBA color.
    #[must_use]
    pub const fn with_bg(mut self, bg: [f32; 4]) -> Self {
        self.bg = bg;
        self
    }

    /// Returns a copy with an updated border RGBA color.
    #[must_use]
    pub const fn with_border(mut self, border: [f32; 4]) -> Self {
        self.border = border;
        self
    }

    /// Returns a copy with an updated opacity (`0.0..=1.0`).
    #[must_use]
    pub const fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// Returns a copy with an updated visual scale factor.
    #[must_use]
    pub const fn with_scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// Linearly interpolates between `self` (`t = 0.0`) and `other` (`t = 1.0`).
    ///
    /// Non-finite `t` values are sanitized (`NaN` -> `0.0`, `+inf` -> `1.0`, `-inf` -> `0.0`)
    /// and clamped to `0.0..=1.0`. Color channels and opacity are clamped to `0.0..=1.0`,
    /// and scale is clamped to non-negative values.
    #[must_use]
    pub fn lerp(&self, other: impl Borrow<Self>, t: f32) -> Self {
        let target = other.borrow();
        let u = sanitize_unit(t);
        Self {
            bg: lerp_rgba(self.bg, target.bg, u),
            border: lerp_rgba(self.border, target.border, u),
            opacity: lerp_f32(self.opacity, target.opacity, u).clamp(0.0, 1.0),
            scale: lerp_f32(self.scale, target.scale, u).max(0.0),
        }
    }
}

impl Default for SurfaceVisual {
    fn default() -> Self {
        Self {
            bg: [0.0, 0.0, 0.0, 0.0],
            border: [0.0, 0.0, 0.0, 0.0],
            opacity: 1.0,
            scale: 1.0,
        }
    }
}

impl Lerp for SurfaceVisual {
    fn lerp(self, other: Self, t: f32) -> Self {
        SurfaceVisual::lerp(&self, other, t)
    }

    fn max_distance(self, other: Self) -> f32 {
        let mut d = (self.opacity - other.opacity)
            .abs()
            .max((self.scale - other.scale).abs());
        for i in 0..4 {
            d = d
                .max((self.bg[i] - other.bg[i]).abs())
                .max((self.border[i] - other.border[i]).abs());
        }
        d
    }
}

/// Declarative multi-state visual style (`:hover`, `:active`, `:focus-visible`, `:disabled`)
/// with implicit transition timing and reduced-motion accessibility support.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InteractiveStyle {
    /// Resting visual state.
    pub base: SurfaceVisual,
    /// Optional visual override while hovered (`:hover`).
    pub hover: Option<SurfaceVisual>,
    /// Optional visual override while pressed/active (`:active`).
    pub active: Option<SurfaceVisual>,
    /// Optional visual override while keyboard focus is visible (`:focus-visible`).
    pub focus_visible: Option<SurfaceVisual>,
    /// Optional visual override while disabled (`:disabled`).
    pub disabled: Option<SurfaceVisual>,
    /// Implicit transition duration in seconds.
    pub transition_secs: f32,
    /// Cubic-bezier curve easing implicit transitions.
    pub curve: CubicBezier,
    /// Reduced-motion policy controlling whether transitions snap immediately.
    pub reduced_motion: ReducedMotionPolicy,
}

impl InteractiveStyle {
    /// Creates an [`InteractiveStyle`] from a resting `base` visual with a `160ms`
    /// `FAST_OUT_SLOW_IN` implicit transition and [`ReducedMotionPolicy::RespectOs`].
    #[must_use]
    pub const fn new(base: SurfaceVisual) -> Self {
        Self {
            base,
            hover: None,
            active: None,
            focus_visible: None,
            disabled: None,
            transition_secs: 0.16,
            curve: CubicBezier::FAST_OUT_SLOW_IN,
            reduced_motion: ReducedMotionPolicy::RespectOs,
        }
    }

    /// Sets the `:hover` visual override.
    #[must_use]
    pub const fn hover(mut self, visual: SurfaceVisual) -> Self {
        self.hover = Some(visual);
        self
    }

    /// Sets the `:active` visual override.
    #[must_use]
    pub const fn active(mut self, visual: SurfaceVisual) -> Self {
        self.active = Some(visual);
        self
    }

    /// Sets the `:focus-visible` visual override.
    #[must_use]
    pub const fn focus_visible(mut self, visual: SurfaceVisual) -> Self {
        self.focus_visible = Some(visual);
        self
    }

    /// Sets the `:disabled` visual override.
    #[must_use]
    pub const fn disabled(mut self, visual: SurfaceVisual) -> Self {
        self.disabled = Some(visual);
        self
    }

    /// Configures the implicit transition duration (seconds) and easing curve.
    #[must_use]
    pub const fn transition(mut self, duration_secs: f32, curve: CubicBezier) -> Self {
        self.transition_secs = duration_secs;
        self.curve = curve;
        self
    }

    /// Sets the [`ReducedMotionPolicy`] applied when sampling transitions.
    #[must_use]
    pub const fn with_reduced_motion(mut self, policy: ReducedMotionPolicy) -> Self {
        self.reduced_motion = policy;
        self
    }

    /// Resolves the active [`SurfaceVisual`] using strict state precedence:
    /// `disabled > active > hover > focus_visible > base`.
    ///
    /// When `disabled` is `true`, interactive states (`active`, `hover`, `focus_visible`)
    /// are suppressed and fall back to `base` if `self.disabled` is `None`.
    #[must_use]
    pub const fn resolve(
        &self,
        hovered: bool,
        pressed: bool,
        focused: bool,
        disabled: bool,
    ) -> SurfaceVisual {
        if disabled {
            return match self.disabled {
                Some(visual) => visual,
                None => self.base,
            };
        }
        if pressed {
            if let Some(visual) = self.active {
                return visual;
            }
        }
        if hovered {
            if let Some(visual) = self.hover {
                return visual;
            }
        }
        if focused {
            if let Some(visual) = self.focus_visible {
                return visual;
            }
        }
        self.base
    }

    /// Samples an implicit transition from `from` to `to` at `elapsed_secs`, honoring
    /// `self.reduced_motion` (assuming OS reduced motion is off; use
    /// [`Self::sample_transition_with_os_motion`] to pass a live OS reduced-motion flag).
    #[must_use]
    pub fn sample_transition(
        &self,
        from: SurfaceVisual,
        to: SurfaceVisual,
        elapsed_secs: f32,
    ) -> SurfaceVisual {
        self.sample_transition_with_os_motion(from, to, elapsed_secs, false)
    }

    /// Samples an implicit transition from `from` to `to` at `elapsed_secs`, honoring
    /// both `self.reduced_motion` and the host `os_reduced_motion` accessibility flag.
    #[must_use]
    pub fn sample_transition_with_os_motion(
        &self,
        from: SurfaceVisual,
        to: SurfaceVisual,
        elapsed_secs: f32,
        os_reduced_motion: bool,
    ) -> SurfaceVisual {
        let duration = self
            .reduced_motion
            .effective_duration(self.transition_secs, os_reduced_motion);
        if !duration.is_finite() || duration <= 0.0 {
            return to;
        }
        if elapsed_secs.is_nan() {
            return from;
        }
        let progress = TweenSpec::new(duration, self.curve).progress(elapsed_secs);
        from.lerp(to, progress)
    }
}

impl Default for InteractiveStyle {
    fn default() -> Self {
        Self::new(SurfaceVisual::default())
    }
}

/// Declarative scroll-driven choreography window mapping a vertical scroll range
/// (`[start_px, end_px]`) to normalized progress, easing, parallax offsets, reveal opacity,
/// and pinned state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollTrigger {
    /// Scroll offset (logical px) where progress begins (`0.0`).
    pub start_px: f32,
    /// Scroll offset (logical px) where progress completes (`1.0`).
    pub end_px: f32,
    /// Whether the target should report pinned while `scroll_y` is inside `[start_px, end_px]`.
    pub pin: bool,
}

impl ScrollTrigger {
    /// Creates an unpinned [`ScrollTrigger`] spanning `[start_px, end_px]`.
    #[must_use]
    pub const fn new(start_px: f32, end_px: f32) -> Self {
        Self {
            start_px,
            end_px,
            pin: false,
        }
    }

    /// Creates a pinned [`ScrollTrigger`] spanning `[start_px, end_px]`.
    #[must_use]
    pub const fn pinned(start_px: f32, end_px: f32) -> Self {
        Self {
            start_px,
            end_px,
            pin: true,
        }
    }

    /// Returns a copy with `pin` updated.
    #[must_use]
    pub const fn with_pin(mut self, pin: bool) -> Self {
        self.pin = pin;
        self
    }

    /// Evaluates normalized linear progress in `0.0..=1.0` for `scroll_y`.
    ///
    /// Returns `0.0` at or before `start_px` and `1.0` at or after `end_px`. For degenerate
    /// ranges (`end_px <= start_px`), snaps to `1.0` once `scroll_y >= start_px`.
    #[must_use]
    pub fn progress(&self, scroll_y: f32) -> f32 {
        if !self.start_px.is_finite() || !self.end_px.is_finite() || scroll_y.is_nan() {
            return 0.0;
        }
        if !scroll_y.is_finite() {
            return if scroll_y.is_sign_positive() { 1.0 } else { 0.0 };
        }
        let span = self.end_px - self.start_px;
        if span <= 0.0 {
            return if scroll_y >= self.start_px { 1.0 } else { 0.0 };
        }
        ((scroll_y - self.start_px) / span).clamp(0.0, 1.0)
    }

    /// Evaluates scroll progress shaped by a [`CubicBezier`] easing curve.
    #[must_use]
    pub fn eased_progress(&self, scroll_y: f32, curve: CubicBezier) -> f32 {
        curve.sample(self.progress(scroll_y))
    }

    /// Computes a clamped parallax translation offset (logical px) across the trigger window.
    ///
    /// Equals `0.0` before `start_px`, `(scroll_y - start_px) * speed` inside `[start_px, end_px]`,
    /// and `(end_px - start_px) * speed` past `end_px`. Negative `speed` shifts upward.
    #[must_use]
    pub fn parallax_offset(&self, scroll_y: f32, speed: f32) -> f32 {
        if !speed.is_finite() || !self.start_px.is_finite() || !self.end_px.is_finite() {
            return 0.0;
        }
        let span = (self.end_px - self.start_px).max(0.0);
        self.progress(scroll_y) * span * speed
    }

    /// Computes smooth eased reveal opacity in `0.0..=1.0` using [`CubicBezier::EASE_IN_OUT`].
    #[must_use]
    pub fn reveal_opacity(&self, scroll_y: f32) -> f32 {
        self.eased_progress(scroll_y, CubicBezier::EASE_IN_OUT)
            .clamp(0.0, 1.0)
    }

    /// Returns `true` when pinning is enabled and `scroll_y` lies within `[start_px, end_px]`.
    #[must_use]
    pub fn is_pinned(&self, scroll_y: f32) -> bool {
        if !self.pin
            || !scroll_y.is_finite()
            || !self.start_px.is_finite()
            || !self.end_px.is_finite()
        {
            return false;
        }
        scroll_y >= self.start_px && scroll_y <= self.end_px
    }
}

/// Declarative interactive surface card that resolves `:hover`, `:active`, `:focus-visible`,
/// and `:disabled` styling from `style` and applies background, border, opacity, and
/// accessibility disabled state to a themed rounded container.
pub fn interactive_card(
    theme: &ThemeTokens,
    style: &InteractiveStyle,
    hovered: bool,
    pressed: bool,
    focused: bool,
    disabled: bool,
    child: impl View,
) -> impl View {
    let visual = style.resolve(hovered, pressed, focused, disabled);
    let hover_bg = if disabled {
        visual.bg
    } else {
        style.hover.map_or(visual.bg, |h| h.bg)
    };
    let border_width = if focused && !disabled { 2.0 } else { 1.0 };

    container(child)
        .pad(16.0)
        .rounded(theme.radius_md())
        .background(visual.bg)
        .hover_background(hover_bg)
        .border(border_width, visual.border)
        .opacity(visual.opacity)
        .disabled(disabled)
        .fill_width()
}

/// Declarative scroll-choreographed reveal wrapper that fades `view` in across `trigger`
/// and applies a subtle vertical entrance lift when unpinned.
pub fn scroll_reveal(view: impl View, scroll_y: f32, trigger: &ScrollTrigger) -> impl View {
    let alpha = trigger.reveal_opacity(scroll_y);
    let lift = if trigger.pin {
        0.0
    } else {
        24.0 * (1.0 - alpha)
    };
    view.pad_edges(lift, 0.0, 0.0, 0.0).opacity(alpha)
}

#[inline]
fn sanitize_unit(t: f32) -> f32 {
    if t.is_nan() {
        0.0
    } else if !t.is_finite() {
        if t.is_sign_positive() { 1.0 } else { 0.0 }
    } else {
        t.clamp(0.0, 1.0)
    }
}

#[inline]
fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp_rgba(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        lerp_f32(a[0], b[0], t).clamp(0.0, 1.0),
        lerp_f32(a[1], b[1], t).clamp(0.0, 1.0),
        lerp_f32(a[2], b[2], t).clamp(0.0, 1.0),
        lerp_f32(a[3], b[3], t).clamp(0.0, 1.0),
    ]
}


#[cfg(test)]
mod tests;
