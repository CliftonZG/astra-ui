#![forbid(unsafe_code)]
//! Opt-in Jetpack Compose-inspired animation and transition primitives backed by `astra_animation`.
//!
//! Provides declarative [`EnterTransition`] / [`ExitTransition`] presets, lifecycle-aware
//! [`animated_visibility_transition`], dual-layer [`crossfade`] and keyed [`animated_content`],
//! spring-driven [`ContentSizeAnimator`] (`Modifier.animateContentSize()`), and
//! [`SharedTransitionScope`] for `.key()` shared-element geometry interpolation.

mod animators;
pub use animators::{ContentSizeAnimator, SharedTransitionScope};
use animators::{effective_progress, enter_frame, exit_frame, normalized_time, slide_padding_edges};


use crate::prelude::*;
use astra_animation::AnimatedVisibilityState;

/// Declarative enter transition specification (Jetpack Compose `EnterTransition`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnterTransition {
    /// Whether opacity fades from `0.0` to `1.0` during entrance.
    pub fade: bool,
    /// Initial vertical offset in logical pixels that eases toward `0.0`.
    pub slide_y: f32,
    /// Initial horizontal offset in logical pixels that eases toward `0.0`.
    pub slide_x: f32,
    /// Initial scale factor (`1.0` means no scaling).
    pub scale_from: f32,
}

impl EnterTransition {
    /// Identity enter transition with no fade, slide, or scale.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            fade: false,
            slide_y: 0.0,
            slide_x: 0.0,
            scale_from: 1.0,
        }
    }

    /// Fades content in from transparent (`0.0`) to opaque (`1.0`).
    #[must_use]
    pub const fn fade_in() -> Self {
        Self {
            fade: true,
            slide_y: 0.0,
            slide_x: 0.0,
            scale_from: 1.0,
        }
    }

    /// Slides content vertically from `px` logical pixels into its resting position.
    #[must_use]
    pub const fn slide_in_vertically(px: f32) -> Self {
        Self {
            fade: false,
            slide_y: px,
            slide_x: 0.0,
            scale_from: 1.0,
        }
    }

    /// Slides content horizontally from `px` logical pixels into its resting position.
    #[must_use]
    pub const fn slide_in_horizontally(px: f32) -> Self {
        Self {
            fade: false,
            slide_y: 0.0,
            slide_x: px,
            scale_from: 1.0,
        }
    }

    /// Scales content in from `from` toward `1.0`.
    #[must_use]
    pub const fn scale_in(from: f32) -> Self {
        Self {
            fade: false,
            slide_y: 0.0,
            slide_x: 0.0,
            scale_from: from,
        }
    }

    /// Combines two enter transitions, enabling fade if either enables it, summing slide offsets,
    /// and multiplying scale factors.
    #[must_use]
    pub fn combine(self, other: Self) -> Self {
        Self {
            fade: self.fade || other.fade,
            slide_y: self.slide_y + other.slide_y,
            slide_x: self.slide_x + other.slide_x,
            scale_from: self.scale_from * other.scale_from,
        }
    }
}

impl Default for EnterTransition {
    fn default() -> Self {
        Self::fade_in()
    }
}

/// Declarative exit transition specification (Jetpack Compose `ExitTransition`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExitTransition {
    /// Whether opacity fades from `1.0` to `0.0` during exit.
    pub fade: bool,
    /// Target vertical offset in logical pixels reached at exit completion.
    pub slide_y: f32,
    /// Target horizontal offset in logical pixels reached at exit completion.
    pub slide_x: f32,
    /// Target scale factor reached at exit completion (`1.0` means no scaling).
    pub scale_from: f32,
}

impl ExitTransition {
    /// Identity exit transition with no fade, slide, or scale.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            fade: false,
            slide_y: 0.0,
            slide_x: 0.0,
            scale_from: 1.0,
        }
    }

    /// Fades content out from opaque (`1.0`) to transparent (`0.0`).
    #[must_use]
    pub const fn fade_out() -> Self {
        Self {
            fade: true,
            slide_y: 0.0,
            slide_x: 0.0,
            scale_from: 1.0,
        }
    }

    /// Slides content vertically toward `px` logical pixels as it exits.
    #[must_use]
    pub const fn slide_out_vertically(px: f32) -> Self {
        Self {
            fade: false,
            slide_y: px,
            slide_x: 0.0,
            scale_from: 1.0,
        }
    }

    /// Slides content horizontally toward `px` logical pixels as it exits.
    #[must_use]
    pub const fn slide_out_horizontally(px: f32) -> Self {
        Self {
            fade: false,
            slide_y: 0.0,
            slide_x: px,
            scale_from: 1.0,
        }
    }

    /// Scales content out toward `to` as it exits.
    #[must_use]
    pub const fn scale_out(to: f32) -> Self {
        Self {
            fade: false,
            slide_y: 0.0,
            slide_x: 0.0,
            scale_from: to,
        }
    }

    /// Combines two exit transitions, enabling fade if either enables it, summing slide offsets,
    /// and multiplying scale factors.
    #[must_use]
    pub fn combine(self, other: Self) -> Self {
        Self {
            fade: self.fade || other.fade,
            slide_y: self.slide_y + other.slide_y,
            slide_x: self.slide_x + other.slide_x,
            scale_from: self.scale_from * other.scale_from,
        }
    }
}

impl Default for ExitTransition {
    fn default() -> Self {
        Self::fade_out()
    }
}

/// Lifecycle-aware Jetpack Compose `AnimatedVisibility` driven by [`AnimatedVisibilityState`].
///
/// Keeps `Exiting` subtrees mounted until `progress >= 1.0`, applies eased opacity and directional
/// slide padding from `enter` / `exit`, and collapses to a zero-size node when `Hidden`.
#[must_use]
pub fn animated_visibility_transition(
    state: AnimatedVisibilityState,
    progress: f32,
    enter: EnterTransition,
    exit: ExitTransition,
    child: impl View + 'static,
) -> impl View {
    animated_visibility_transition_with_policy(
        state,
        progress,
        enter,
        exit,
        ReducedMotionPolicy::AlwaysFull,
        false,
        child,
    )
}

/// Variant of [`animated_visibility_transition`] honoring a [`ReducedMotionPolicy`].
#[must_use]
pub fn animated_visibility_transition_with_policy(
    state: AnimatedVisibilityState,
    progress: f32,
    enter: EnterTransition,
    exit: ExitTransition,
    policy: ReducedMotionPolicy,
    os_reduced_motion: bool,
    child: impl View + 'static,
) -> impl View {
    let t = effective_progress(progress, policy, os_reduced_motion);
    let eased = CubicBezier::FAST_OUT_SLOW_IN.sample(t);

    let (mounted, alpha, offset_x, offset_y) = match state {
        AnimatedVisibilityState::Hidden => (false, 0.0, 0.0, 0.0),
        AnimatedVisibilityState::Visible => (true, 1.0, 0.0, 0.0),
        AnimatedVisibilityState::Entering => {
            let (a, ox, oy) = enter_frame(enter, eased);
            (true, a, ox, oy)
        }
        AnimatedVisibilityState::Exiting => {
            if t >= 1.0 {
                (false, 0.0, 0.0, 0.0)
            } else {
                let (a, ox, oy) = exit_frame(exit, eased);
                (true, a, ox, oy)
            }
        }
    };

    let [top, right, bottom, left] = slide_padding_edges(offset_x, offset_y);
    either_view(
        mounted,
        move || {
            container(child)
                .pad_edges(top, right, bottom, left)
                .opacity(alpha)
                .fill_width()
        },
        || container(spacer()).width(0.0).height(0.0),
    )
}

/// Jetpack Compose `Crossfade`: simultaneously fades out `prev` and fades in `next` inside a
/// `zstack()`.
#[must_use]
pub fn crossfade(
    elapsed_secs: f32,
    duration_secs: f32,
    prev: impl View + 'static,
    next: impl View + 'static,
) -> impl View {
    let t = normalized_time(elapsed_secs, duration_secs);
    let eased = CubicBezier::FAST_OUT_SLOW_IN.sample(t);
    let prev_alpha = (1.0 - eased).clamp(0.0, 1.0);
    let next_alpha = eased.clamp(0.0, 1.0);

    zstack()
        .push(container(prev).opacity(prev_alpha).fill_width())
        .push(container(next).opacity(next_alpha).fill_width())
}

/// Jetpack Compose `AnimatedContent`: keyed dual-mounted content swap applying `exit` to `prev`
/// and `enter` to `next` inside a `zstack()`.
#[must_use]
pub fn animated_content(
    elapsed_secs: f32,
    duration_secs: f32,
    enter: EnterTransition,
    exit: ExitTransition,
    prev: impl View + 'static,
    next: impl View + 'static,
) -> impl View {
    let t = normalized_time(elapsed_secs, duration_secs);
    let eased = CubicBezier::FAST_OUT_SLOW_IN.sample(t);

    let (exit_alpha, exit_ox, exit_oy) = exit_frame(exit, eased);
    let [et, er, eb, el] = slide_padding_edges(exit_ox, exit_oy);

    let (enter_alpha, enter_ox, enter_oy) = enter_frame(enter, eased);
    let [nt, nr, nb, nl] = slide_padding_edges(enter_ox, enter_oy);

    zstack()
        .push(
            container(prev)
                .pad_edges(et, er, eb, el)
                .opacity(exit_alpha)
                .fill_width()
                .key("animated-content-exit"),
        )
        .push(
            container(next)
                .pad_edges(nt, nr, nb, nl)
                .opacity(enter_alpha)
                .fill_width()
                .key("animated-content-enter"),
        )
}


#[cfg(test)]
mod tests;
