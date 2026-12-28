#![forbid(unsafe_code)]
//! Opt-in SwiftUI-inspired scroll visual effects, phase/keyframe animators, redacted placeholders,
//! and aligned overlay/background composition primitives.
//!
//! - [`ScrollTransitionPhase`], [`ScrollVisualEffect`], [`evaluate_scroll_transition`], and
//!   [`scroll_transition_view`] for SwiftUI `.scrollTransition` viewport-edge effects.
//! - [`PhaseAnimator`] and [`keyframe_sample`] for cyclic multi-phase state machines and
//!   multi-step pulse/shake/bounce keyframe tracks.
//! - [`RedactionReason`] and [`redacted`] for SwiftUI `.redacted(reason:)` shimmer/privacy masks.
//! - [`OverlayAlign`], [`overlay_aligned`], and [`background_aligned`] for SwiftUI
//!   `.overlay(alignment:)` and `.background(alignment:)` layer composition.

use crate::prelude::*;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::ViewNode;

/// Fraction of viewport height at the top and bottom edges where scroll transitions ease in/out.
const SCROLL_EDGE_ZONE_RATIO: f32 = 0.2;
/// Maximum opacity reduction at the viewport edge (`1.0 -> 0.35`).
const SCROLL_OPACITY_DROP: f32 = 0.65;
/// Maximum uniform scale reduction at the viewport edge (`1.0 -> 0.88`).
const SCROLL_SCALE_DROP: f32 = 0.12;
/// Maximum vertical parallax offset in logical pixels at the viewport edge.
const SCROLL_MAX_OFFSET_Y: f32 = 12.0;
/// Maximum backdrop blur radius in logical pixels at the viewport edge.
const SCROLL_MAX_BLUR: f32 = 4.0;

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a.clamp(0.0, 1.0))
}

/// Phase of an item passing through a scrollable viewport (SwiftUI `ScrollTransitionPhase`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScrollTransitionPhase {
    /// Item is entering or exiting near the top/leading viewport edge.
    TopLeading,
    /// Item is fully settled inside the central viewport region.
    Identity,
    /// Item is entering or exiting near the bottom/trailing viewport edge.
    BottomTrailing,
}

impl ScrollTransitionPhase {
    /// Returns `true` when the item is in the neutral [`Self::Identity`] phase.
    #[must_use]
    pub const fn is_identity(self) -> bool {
        matches!(self, Self::Identity)
    }
}

/// Visual effect parameters produced by [`evaluate_scroll_transition`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollVisualEffect {
    /// Foreground opacity in `0.0..=1.0`.
    pub opacity: f32,
    /// Uniform visual scale factor (`1.0` at identity).
    pub scale: f32,
    /// Vertical offset in logical pixels (`0.0` at identity; negative near top, positive near bottom).
    pub offset_y: f32,
    /// Soft blur radius in logical pixels (`0.0` at identity).
    pub blur: f32,
}

impl ScrollVisualEffect {
    /// Neutral visual effect with full opacity, unit scale, zero offset, and zero blur.
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            opacity: 1.0,
            scale: 1.0,
            offset_y: 0.0,
            blur: 0.0,
        }
    }
}

impl Default for ScrollVisualEffect {
    fn default() -> Self {
        Self::identity()
    }
}

/// Evaluates the [`ScrollTransitionPhase`] and [`ScrollVisualEffect`] for an item whose vertical
/// center is at `item_center_y` inside a viewport of height `viewport_h`.
///
/// Items within the top or bottom 20% edge bands transition smoothly using
/// [`CubicBezier::EASE_IN_OUT`]; items in the central 60% band receive
/// [`ScrollTransitionPhase::Identity`] and [`ScrollVisualEffect::identity()`].
#[must_use]
pub fn evaluate_scroll_transition(
    item_center_y: f32,
    viewport_h: f32,
) -> (ScrollTransitionPhase, ScrollVisualEffect) {
    if !viewport_h.is_finite() || viewport_h <= 0.0 || !item_center_y.is_finite() {
        return (
            ScrollTransitionPhase::Identity,
            ScrollVisualEffect::identity(),
        );
    }

    let edge_zone = (viewport_h * SCROLL_EDGE_ZONE_RATIO).max(1.0);
    if item_center_y < edge_zone {
        let raw = (1.0 - item_center_y / edge_zone).clamp(0.0, 1.0);
        let eased = CubicBezier::EASE_IN_OUT.sample(raw);
        let effect = ScrollVisualEffect {
            opacity: (1.0 - SCROLL_OPACITY_DROP * eased).clamp(0.0, 1.0),
            scale: (1.0 - SCROLL_SCALE_DROP * eased).clamp(0.0, 1.0),
            offset_y: -SCROLL_MAX_OFFSET_Y * eased,
            blur: SCROLL_MAX_BLUR * eased,
        };
        (ScrollTransitionPhase::TopLeading, effect)
    } else if item_center_y > viewport_h - edge_zone {
        let raw = ((item_center_y - (viewport_h - edge_zone)) / edge_zone).clamp(0.0, 1.0);
        let eased = CubicBezier::EASE_IN_OUT.sample(raw);
        let effect = ScrollVisualEffect {
            opacity: (1.0 - SCROLL_OPACITY_DROP * eased).clamp(0.0, 1.0),
            scale: (1.0 - SCROLL_SCALE_DROP * eased).clamp(0.0, 1.0),
            offset_y: SCROLL_MAX_OFFSET_Y * eased,
            blur: SCROLL_MAX_BLUR * eased,
        };
        (ScrollTransitionPhase::BottomTrailing, effect)
    } else {
        (
            ScrollTransitionPhase::Identity,
            ScrollVisualEffect::identity(),
        )
    }
}

/// Wraps `child` with SwiftUI-style `.scrollTransition` visual effects evaluated for
/// `(item_center_y, viewport_h)`.
#[must_use]
pub fn scroll_transition_view(
    item_center_y: f32,
    viewport_h: f32,
    child: impl View + 'static,
) -> impl View {
    let (_phase, effect) = evaluate_scroll_transition(item_center_y, viewport_h);
    let top_pad = effect.offset_y.max(0.0);
    let bottom_pad = (-effect.offset_y).max(0.0);
    let scale_inset = (1.0 - effect.scale).max(0.0) * 24.0;

    container(child)
        .pad_edges(top_pad, scale_inset, bottom_pad, scale_inset)
        .opacity(effect.opacity)
        .when(effect.blur > 0.01, |v| v.frosted_glass(effect.blur))
}

/// Cyclic multi-phase state machine mirroring SwiftUI's `PhaseAnimator`.
///
/// Steps through `phases` in order every `phase_duration_secs` seconds and wraps seamlessly
/// back to index `0` after the final phase.
#[derive(Debug, Clone, PartialEq)]
pub struct PhaseAnimator<P: Clone + PartialEq> {
    /// Ordered list of animation phases (must be non-empty).
    pub phases: Vec<P>,
    /// Index of the currently active phase in [`Self::phases`].
    pub current_index: usize,
    /// Duration of each phase in seconds before advancing to the next phase.
    pub phase_duration_secs: f32,
    elapsed_secs: f32,
}

impl<P: Clone + PartialEq> PhaseAnimator<P> {
    /// Creates a new [`PhaseAnimator`] starting at phase index `0`.
    ///
    /// # Panics
    ///
    /// Panics if `phases` is empty.
    #[must_use]
    pub fn new(phases: Vec<P>, phase_duration_secs: f32) -> Self {
        assert!(
            !phases.is_empty(),
            "PhaseAnimator requires at least one phase"
        );
        let duration = if phase_duration_secs.is_finite() && phase_duration_secs > 0.0 {
            phase_duration_secs
        } else {
            1.0
        };
        Self {
            phases,
            current_index: 0,
            phase_duration_secs: duration,
            elapsed_secs: 0.0,
        }
    }

    fn effective_duration(&self) -> f32 {
        if self.phase_duration_secs.is_finite() && self.phase_duration_secs > 0.0 {
            self.phase_duration_secs
        } else {
            1.0
        }
    }

    /// Returns a reference to the currently active phase.
    #[must_use]
    pub fn current_phase(&self) -> &P {
        &self.phases[self.current_index % self.phases.len()]
    }

    /// Returns normalized elapsed progress (`0.0..=1.0`) within the current phase.
    #[must_use]
    pub fn phase_progress(&self) -> f32 {
        (self.elapsed_secs / self.effective_duration()).clamp(0.0, 1.0)
    }

    /// Advances the animator clock by `dt_secs` seconds, cycling through phases as needed,
    /// and returns a reference to the active phase.
    pub fn advance(&mut self, dt_secs: f32) -> &P {
        if dt_secs.is_finite() && dt_secs > 0.0 && !self.phases.is_empty() {
            let dur = self.effective_duration();
            self.elapsed_secs += dt_secs;
            if self.elapsed_secs >= dur {
                let steps = (self.elapsed_secs / dur).floor() as usize;
                self.current_index = (self.current_index + steps) % self.phases.len();
                self.elapsed_secs = (self.elapsed_secs - steps as f32 * dur).max(0.0);
            }
        }
        self.current_phase()
    }

    /// Resets the animator back to phase index `0` with zero elapsed time.
    pub fn reset(&mut self) {
        self.current_index = 0;
        self.elapsed_secs = 0.0;
    }
}

/// Evaluates a multi-step keyframe `track` of `(time, value)` pairs at sample time `t`,
/// easing each segment with `curve` (ideal for pulse, shake, and bounce animations).
///
/// Assumes `track` is sorted by ascending timestamp. Returns `0.0` when `track` is empty,
/// and clamps to the first/last keyframe value outside the track's time span.
#[must_use]
pub fn keyframe_sample(track: &[(f32, f32)], t: f32, curve: CubicBezier) -> f32 {
    let Some(&(first_t, first_v)) = track.first() else {
        return 0.0;
    };
    let Some(&(last_t, last_v)) = track.last() else {
        return first_v;
    };
    if track.len() == 1 || t.is_nan() || t <= first_t {
        return first_v;
    }
    if t >= last_t {
        return last_v;
    }

    for pair in track.windows(2) {
        let (t0, v0) = pair[0];
        let (t1, v1) = pair[1];
        if t <= t1 {
            let span = t1 - t0;
            if !span.is_finite() || span <= f32::EPSILON {
                return v1;
            }
            let local_t = ((t - t0) / span).clamp(0.0, 1.0);
            let eased = curve.sample(local_t);
            return v0 + (v1 - v0) * eased;
        }
    }

    last_v
}

/// Reason why a view's content is masked by [`redacted`] (SwiftUI `RedactionReasons`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RedactionReason {
    /// Loading skeleton placeholder while async data is pending.
    Placeholder,
    /// Privacy-preserving mask for sensitive content (e.g. lock screen or screen share).
    Privacy,
}

/// SwiftUI `.redacted(reason:)`: renders `child` when `reason` is `None`, or substitutes a
/// rounded shimmer/skeleton placeholder of identical `(width, height)` dimensions when
/// `reason` is `Some(_)`.
#[must_use]
pub fn redacted(
    theme: &ThemeTokens,
    reason: Option<RedactionReason>,
    width: f32,
    height: f32,
    child: impl View + 'static,
) -> impl View {
    let w = width.max(1.0);
    let h = height.max(1.0);
    let radius = (h * 0.25).clamp(4.0, theme.radius_md());
    let surface_bg = with_alpha(theme.surface, 0.72);
    let privacy_bg = with_alpha(theme.foreground, 0.14);
    let privacy_border = theme.border();

    either_view(
        reason.is_none(),
        move || child,
        move || match reason.unwrap_or(RedactionReason::Placeholder) {
            RedactionReason::Placeholder => container(skeleton(w, h).rounded(radius))
                .size(w, h)
                .rounded(radius)
                .background(surface_bg)
                .erase(),
            RedactionReason::Privacy => container(skeleton(w, h).rounded(radius))
                .size(w, h)
                .rounded(radius)
                .background(privacy_bg)
                .border(1.0, privacy_border)
                .frosted_glass(6.0)
                .erase(),
        },
    )
}

/// Alignment anchor for [`overlay_aligned`] and [`background_aligned`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OverlayAlign {
    /// Top-leading (top-left in LTR) corner.
    TopLeading,
    /// Top-trailing (top-right in LTR) corner.
    TopTrailing,
    /// Centered horizontally and vertically.
    #[default]
    Center,
    /// Bottom-leading (bottom-left in LTR) corner.
    BottomLeading,
    /// Bottom-trailing (bottom-right in LTR) corner.
    BottomTrailing,
}

fn align_layer(align: OverlayAlign, content: impl View + 'static) -> ViewNode {
    match align {
        OverlayAlign::TopLeading => col![0.0;
            row![0.0; content, spacer()].fill_width(),
            spacer(),
        ]
        .fill_max_size()
        .erase(),
        OverlayAlign::TopTrailing => col![0.0;
            row![0.0; spacer(), content].fill_width(),
            spacer(),
        ]
        .fill_max_size()
        .erase(),
        OverlayAlign::Center => col![0.0;
            spacer(),
            row![0.0; spacer(), content, spacer()].fill_width(),
            spacer(),
        ]
        .fill_max_size()
        .erase(),
        OverlayAlign::BottomLeading => col![0.0;
            spacer(),
            row![0.0; content, spacer()].fill_width(),
        ]
        .fill_max_size()
        .erase(),
        OverlayAlign::BottomTrailing => col![0.0;
            spacer(),
            row![0.0; spacer(), content].fill_width(),
        ]
        .fill_max_size()
        .erase(),
    }
}

/// SwiftUI `.overlay(alignment:)`: layers `overlay` above `base` anchored at `align`.
#[must_use]
pub fn overlay_aligned(
    align: OverlayAlign,
    base: impl View + 'static,
    overlay: impl View + 'static,
) -> impl View {
    zstack().push(base).push(align_layer(align, overlay))
}

/// SwiftUI `.background(alignment:)`: layers `bg` behind `base` anchored at `align`.
#[must_use]
pub fn background_aligned(
    align: OverlayAlign,
    base: impl View + 'static,
    bg: impl View + 'static,
) -> impl View {
    zstack().push(align_layer(align, bg)).push(base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AstraApp, Constraints, StyleSheet, ThemeTokens};

    fn test_constraints() -> Constraints {
        Constraints {
            max_width: 480.0,
            max_height: 360.0,
        }
    }

    #[test]
    fn evaluate_scroll_transition_resolves_all_phases_and_bounds() {
        let viewport = 500.0;

        let (top_phase, top_fx) = evaluate_scroll_transition(0.0, viewport);
        assert_eq!(top_phase, ScrollTransitionPhase::TopLeading);
        assert!(!top_phase.is_identity());
        assert!(top_fx.opacity < 0.5);
        assert!(top_fx.scale < 1.0);
        assert!(top_fx.offset_y < 0.0);
        assert!(top_fx.blur > 0.0);

        let (mid_phase, mid_fx) = evaluate_scroll_transition(250.0, viewport);
        assert_eq!(mid_phase, ScrollTransitionPhase::Identity);
        assert!(mid_phase.is_identity());
        assert_eq!(mid_fx, ScrollVisualEffect::identity());

        let (bot_phase, bot_fx) = evaluate_scroll_transition(500.0, viewport);
        assert_eq!(bot_phase, ScrollTransitionPhase::BottomTrailing);
        assert!((bot_fx.opacity - top_fx.opacity).abs() < 1e-4);
        assert!((bot_fx.scale - top_fx.scale).abs() < 1e-4);
        assert!((bot_fx.offset_y + top_fx.offset_y).abs() < 1e-4);
        assert!((bot_fx.blur - top_fx.blur).abs() < 1e-4);

        let (fallback_phase, fallback_fx) = evaluate_scroll_transition(10.0, 0.0);
        assert_eq!(fallback_phase, ScrollTransitionPhase::Identity);
        assert_eq!(fallback_fx, ScrollVisualEffect::identity());
    }

    #[test]
    fn scroll_transition_view_mounts_and_applies_edge_opacity() {
        let mut next_id = 1;
        let edge_node = scroll_transition_view(10.0, 500.0, text("Row")).into_node(&mut next_id);
        let center_node = scroll_transition_view(250.0, 500.0, text("Row")).into_node(&mut next_id);

        assert!(edge_node.modifiers.opacity.unwrap_or(1.0) < 0.99);
        assert!((center_node.modifiers.opacity.unwrap_or(0.0) - 1.0).abs() < 1e-4);

        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let frame = app.mount_and_render(
            scroll_transition_view(20.0, 400.0, text("Scrolling item")),
            test_constraints(),
        );
        assert!(frame.layouts_recomputed > 0);
    }

    #[test]
    fn phase_animator_cycles_wraps_and_resets() {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum Pulse {
            Idle,
            Expand,
            Settle,
        }

        let mut anim = PhaseAnimator::new(vec![Pulse::Idle, Pulse::Expand, Pulse::Settle], 0.5);
        assert_eq!(*anim.current_phase(), Pulse::Idle);
        assert_eq!(anim.current_index, 0);

        // Partial step stays on Idle.
        assert_eq!(*anim.advance(0.25), Pulse::Idle);
        assert!((anim.phase_progress() - 0.5).abs() < 1e-4);

        // Crossing duration advances to Expand.
        assert_eq!(*anim.advance(0.30), Pulse::Expand);
        assert_eq!(anim.current_index, 1);

        // Multi-step jump wraps back to Idle (1 + 2 = 3 % 3 = 0).
        assert_eq!(*anim.advance(1.0), Pulse::Idle);
        assert_eq!(anim.current_index, 0);

        // Non-positive dt is a no-op.
        assert_eq!(*anim.advance(-1.0), Pulse::Idle);
        assert_eq!(*anim.advance(f32::NAN), Pulse::Idle);

        anim.advance(0.6);
        assert_eq!(*anim.current_phase(), Pulse::Expand);
        anim.reset();
        assert_eq!(*anim.current_phase(), Pulse::Idle);
        assert_eq!(anim.current_index, 0);
        assert!((anim.phase_progress() - 0.0).abs() < 1e-6);
    }

    #[test]
    fn keyframe_sample_interpolates_multi_step_tracks_and_edge_cases() {
        let pulse = [(0.0, 0.0), (0.5, 10.0), (1.0, 0.0)];

        assert!((keyframe_sample(&pulse, -0.5, CubicBezier::LINEAR) - 0.0).abs() < 1e-4);
        assert!((keyframe_sample(&pulse, 0.25, CubicBezier::LINEAR) - 5.0).abs() < 1e-4);
        assert!((keyframe_sample(&pulse, 0.5, CubicBezier::LINEAR) - 10.0).abs() < 1e-4);
        assert!((keyframe_sample(&pulse, 0.75, CubicBezier::LINEAR) - 5.0).abs() < 1e-4);
        assert!((keyframe_sample(&pulse, 1.5, CubicBezier::LINEAR) - 0.0).abs() < 1e-4);

        // Curved interpolation (LINEAR_OUT_SLOW_IN rises faster than linear at midpoint).
        let curved_mid = keyframe_sample(&pulse, 0.25, CubicBezier::LINEAR_OUT_SLOW_IN);
        assert!(curved_mid > 5.0 && curved_mid < 10.0);

        // Empty and single-frame edge cases.
        assert_eq!(keyframe_sample(&[], 0.5, CubicBezier::LINEAR), 0.0);
        assert_eq!(keyframe_sample(&[(0.2, 42.0)], 0.9, CubicBezier::LINEAR), 42.0);
    }

    #[test]
    fn redacted_renders_real_child_when_none_and_skeleton_when_some() {
        let theme = ThemeTokens::dark();
        let mut next_id = 1;

        let real_node = redacted(&theme, None, 140.0, 20.0, text("Secret API Key"))
            .into_node(&mut next_id);
        assert_eq!(real_node.kind.as_str(), "Text");
        assert_eq!(real_node.label.as_deref(), Some("Secret API Key"));

        let placeholder_node = redacted(
            &theme,
            Some(RedactionReason::Placeholder),
            140.0,
            20.0,
            text("Secret API Key"),
        )
        .into_node(&mut next_id);
        assert_eq!(placeholder_node.kind.as_str(), "Container");
        assert_eq!(placeholder_node.modifiers.width, Some(140.0));
        assert_eq!(placeholder_node.modifiers.height, Some(20.0));
        assert_eq!(placeholder_node.children[0].kind.as_str(), "Skeleton");

        let privacy_node = redacted(
            &theme,
            Some(RedactionReason::Privacy),
            140.0,
            20.0,
            text("Secret API Key"),
        )
        .into_node(&mut next_id);
        assert_eq!(privacy_node.modifiers.width, Some(140.0));
        assert_eq!(privacy_node.modifiers.height, Some(20.0));
        assert_eq!(privacy_node.children[0].kind.as_str(), "Skeleton");

        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        let frame = app.mount_and_render(
            redacted(&theme, Some(RedactionReason::Placeholder), 140.0, 20.0, text("Hidden")),
            test_constraints(),
        );
        assert!(frame.layouts_recomputed > 0);
    }

    #[test]
    fn overlay_aligned_places_overlay_above_base_for_all_alignments() {
        let alignments = [
            OverlayAlign::TopLeading,
            OverlayAlign::TopTrailing,
            OverlayAlign::Center,
            OverlayAlign::BottomLeading,
            OverlayAlign::BottomTrailing,
        ];

        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        for align in alignments {
            let mut next_id = 1;
            let node = overlay_aligned(align, text("Base"), text("Badge")).into_node(&mut next_id);
            assert_eq!(node.kind.as_str(), "ZStack");
            assert_eq!(node.children.len(), 2);
            // Base is first (underneath), aligned overlay layer is second (on top).
            assert_eq!(node.children[0].kind.as_str(), "Text");
            assert_eq!(node.children[0].label.as_deref(), Some("Base"));
            assert_eq!(node.children[1].kind.as_str(), "VStack");

            let frame = app.mount_and_render(
                overlay_aligned(align, container(text("Base")).size(120.0, 60.0), dot(8.0)),
                test_constraints(),
            );
            assert!(frame.layouts_recomputed > 0);
        }
    }

    #[test]
    fn background_aligned_places_bg_behind_base_for_all_alignments() {
        let alignments = [
            OverlayAlign::TopLeading,
            OverlayAlign::TopTrailing,
            OverlayAlign::Center,
            OverlayAlign::BottomLeading,
            OverlayAlign::BottomTrailing,
        ];

        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        for align in alignments {
            let mut next_id = 1;
            let node =
                background_aligned(align, text("Foreground"), dot(24.0)).into_node(&mut next_id);
            assert_eq!(node.kind.as_str(), "ZStack");
            assert_eq!(node.children.len(), 2);
            // Aligned background layer is first (underneath), base is second (on top).
            assert_eq!(node.children[0].kind.as_str(), "VStack");
            assert_eq!(node.children[1].kind.as_str(), "Text");
            assert_eq!(node.children[1].label.as_deref(), Some("Foreground"));

            let frame = app.mount_and_render(
                background_aligned(align, text("Foreground"), dot(24.0)),
                test_constraints(),
            );
            assert!(frame.layouts_recomputed > 0);
        }
    }
}
