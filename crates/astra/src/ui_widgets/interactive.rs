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
mod tests {
    use super::*;

    fn approx_eq(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    fn sample_style() -> InteractiveStyle {
        let base = SurfaceVisual::new([0.1, 0.1, 0.12, 1.0], [0.2, 0.2, 0.25, 1.0], 1.0, 1.0);
        let focus = SurfaceVisual::new([0.12, 0.12, 0.16, 1.0], [0.3, 0.6, 1.0, 1.0], 1.0, 1.0);
        let hover = SurfaceVisual::new([0.16, 0.16, 0.20, 1.0], [0.4, 0.4, 0.5, 1.0], 1.0, 1.02);
        let active = SurfaceVisual::new([0.08, 0.08, 0.10, 1.0], [0.5, 0.7, 1.0, 1.0], 0.95, 0.98);
        let disabled = SurfaceVisual::new([0.05, 0.05, 0.06, 0.5], [0.1, 0.1, 0.1, 0.3], 0.45, 1.0);

        InteractiveStyle::new(base)
            .focus_visible(focus)
            .hover(hover)
            .active(active)
            .disabled(disabled)
            .transition(0.2, CubicBezier::LINEAR)
    }

    #[test]
    fn state_precedence_disabled_active_hover_focus_base() {
        let style = sample_style();

        // disabled beats everything
        assert_eq!(
            style.resolve(true, true, true, true),
            style.disabled.unwrap()
        );
        // active beats hover, focus, base
        assert_eq!(style.resolve(true, true, true, false), style.active.unwrap());
        // hover beats focus, base
        assert_eq!(style.resolve(true, false, true, false), style.hover.unwrap());
        // focus beats base
        assert_eq!(
            style.resolve(false, false, true, false),
            style.focus_visible.unwrap()
        );
        // resting falls back to base
        assert_eq!(style.resolve(false, false, false, false), style.base);

        // disabled with no explicit disabled override suppresses hover/active/focus and returns base
        let mut no_disabled = style;
        no_disabled.disabled = None;
        assert_eq!(no_disabled.resolve(true, true, true, true), no_disabled.base);

        // active=None falls through to hover when both pressed and hovered
        let mut no_active = style;
        no_active.active = None;
        assert_eq!(
            no_active.resolve(true, true, true, false),
            no_active.hover.unwrap()
        );
    }

    #[test]
    fn surface_visual_lerp_interpolates_colors_opacity_and_scale() {
        let a = SurfaceVisual::new([0.0, 0.2, 0.4, 0.5], [0.2, 0.2, 0.2, 1.0], 0.4, 0.9);
        let b = SurfaceVisual::new([1.0, 0.6, 0.8, 1.0], [0.8, 0.4, 0.6, 0.0], 1.0, 1.1);

        let mid = a.lerp(b, 0.5);
        assert!(approx_eq(mid.bg[0], 0.5));
        assert!(approx_eq(mid.bg[1], 0.4));
        assert!(approx_eq(mid.bg[2], 0.6));
        assert!(approx_eq(mid.bg[3], 0.75));
        assert!(approx_eq(mid.border[0], 0.5));
        assert!(approx_eq(mid.border[3], 0.5));
        assert!(approx_eq(mid.opacity, 0.7));
        assert!(approx_eq(mid.scale, 1.0));

        // By-value and clamping checks
        assert_eq!(a.lerp(b, -1.0), a);
        assert_eq!(a.lerp(b, 2.5), b);
        assert_eq!(a.lerp(b, f32::NAN), a);
        assert_eq!(<SurfaceVisual as Lerp>::lerp(a, b, 0.5), mid);
    }

    #[test]
    fn sample_transition_respects_curve_and_reduced_motion() {
        let style = sample_style();
        let from = style.base;
        let to = style.hover.unwrap();

        // Linear 0.2s transition at 0.1s -> exact midpoint
        let half = style.sample_transition(from, to, 0.1);
        assert!(approx_eq(half.scale, 1.01));
        assert!(approx_eq(half.bg[0], 0.13));

        // RespectOs snaps when OS reduced motion is active
        let snapped_os = style.sample_transition_with_os_motion(from, to, 0.0, true);
        assert_eq!(snapped_os, to);

        // AlwaysInstant snaps even when OS reduced motion is false
        let instant = style.with_reduced_motion(ReducedMotionPolicy::AlwaysInstant);
        assert_eq!(instant.sample_transition(from, to, 0.0), to);

        // AlwaysFull animates even when OS reduced motion is true
        let full = style.with_reduced_motion(ReducedMotionPolicy::AlwaysFull);
        let half_full = full.sample_transition_with_os_motion(from, to, 0.1, true);
        assert!(approx_eq(half_full.scale, 1.01));
    }

    #[test]
    fn scroll_trigger_progress_clamping_and_edge_cases() {
        let trigger = ScrollTrigger::new(100.0, 300.0);

        assert!(approx_eq(trigger.progress(-50.0), 0.0));
        assert!(approx_eq(trigger.progress(100.0), 0.0));
        assert!(approx_eq(trigger.progress(200.0), 0.5));
        assert!(approx_eq(trigger.progress(300.0), 1.0));
        assert!(approx_eq(trigger.progress(999.0), 1.0));
        assert!(approx_eq(trigger.progress(f32::NAN), 0.0));
        assert!(approx_eq(trigger.progress(f32::INFINITY), 1.0));
        assert!(approx_eq(trigger.progress(f32::NEG_INFINITY), 0.0));

        // Degenerate zero-span trigger snaps cleanly at start_px
        let instant = ScrollTrigger::new(200.0, 200.0);
        assert!(approx_eq(instant.progress(199.9), 0.0));
        assert!(approx_eq(instant.progress(200.0), 1.0));
    }

    #[test]
    fn scroll_trigger_parallax_reveal_and_pinning() {
        let trigger = ScrollTrigger::pinned(100.0, 500.0);

        // Pinning bounds
        assert!(!trigger.is_pinned(99.9));
        assert!(trigger.is_pinned(100.0));
        assert!(trigger.is_pinned(300.0));
        assert!(trigger.is_pinned(500.0));
        assert!(!trigger.is_pinned(500.1));

        // Unpinned trigger never pins
        assert!(!trigger.with_pin(false).is_pinned(300.0));

        // Parallax clamps outside [start_px, end_px] and scales linearly inside
        assert!(approx_eq(trigger.parallax_offset(50.0, 0.5), 0.0));
        assert!(approx_eq(trigger.parallax_offset(300.0, 0.5), 100.0));
        assert!(approx_eq(trigger.parallax_offset(300.0, -0.25), -50.0));
        assert!(approx_eq(trigger.parallax_offset(900.0, 0.5), 200.0));
        assert!(approx_eq(trigger.parallax_offset(300.0, f32::NAN), 0.0));

        // Reveal opacity endpoints and monotonicity
        let start_alpha = trigger.reveal_opacity(100.0);
        let mid_alpha = trigger.reveal_opacity(300.0);
        let end_alpha = trigger.reveal_opacity(500.0);
        assert!(approx_eq(start_alpha, 0.0));
        assert!(mid_alpha > 0.0 && mid_alpha < 1.0);
        assert!(approx_eq(end_alpha, 1.0));
        assert!(approx_eq(
            trigger.eased_progress(300.0, CubicBezier::LINEAR),
            0.5
        ));
    }

    #[test]
    fn interactive_card_and_scroll_reveal_builders_mount_cleanly() {
        let theme = ThemeTokens::dark();
        let style = sample_style();

        let mut next_id = 1;
        let card_node = interactive_card(
            &theme,
            &style,
            false,
            false,
            true,
            false,
            text("Focusable Card"),
        )
        .into_node(&mut next_id);
        assert_eq!(
            card_node.modifiers.background,
            Some(style.focus_visible.unwrap().bg)
        );
        assert_eq!(
            card_node.modifiers.border,
            Some((2.0, style.focus_visible.unwrap().border))
        );
        assert_eq!(card_node.modifiers.enabled, Some(true));

        let trigger = ScrollTrigger::new(0.0, 200.0);
        let mut next_id = 1;
        let revealed = scroll_reveal(text("Hero"), 100.0, &trigger).into_node(&mut next_id);
        let alpha = revealed.modifiers.opacity.expect("opacity set");
        assert!(alpha > 0.0 && alpha < 1.0);
        assert!(revealed.modifiers.padding_edges.is_some());

        // Mount both in AstraApp to verify end-to-end pipeline compatibility
        let mut app = AstraApp::new(theme, StyleSheet::default());
        let root = vstack(12.0)
            .push(interactive_card(
                &ThemeTokens::dark(),
                &style,
                true,
                false,
                false,
                false,
                text("Hovered"),
            ))
            .push(scroll_reveal(text("Revealed"), 200.0, &trigger));
        let frame = app.mount_and_render(
            root,
            Constraints {
                max_width: 600.0,
                max_height: 400.0,
            },
        );
        assert!(frame.layouts_recomputed > 0);
    }
}
