use super::{sanitize_finite, with_alpha};
use crate::prelude::*;
use astra_style_layout::{Color, ThemeTokens};

/// Settled or target dismissal direction for [`SwipeToDismissState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DismissDirection {
    /// Item is resting in its normal non-dismissed position.
    #[default]
    Settled,
    /// Item was swiped from leading edge to trailing edge (positive horizontal offset).
    StartToEnd,
    /// Item was swiped from trailing edge to leading edge (negative horizontal offset).
    EndToStart,
}

/// Gesture state for Jetpack Compose-style [`swipe_to_dismiss_box`].
#[derive(Debug, Clone, PartialEq)]
pub struct SwipeToDismissState {
    /// Current horizontal drag offset in logical pixels.
    pub offset: f32,
    /// Absolute pixel distance required to commit dismissal on release.
    pub threshold: f32,
    /// Last settled dismissal direction.
    pub direction: DismissDirection,
}

impl SwipeToDismissState {
    /// Creates a new resting [`SwipeToDismissState`] with dismissal `threshold` in logical pixels.
    #[must_use]
    pub fn new(threshold: f32) -> Self {
        let safe_threshold = sanitize_finite(threshold, 120.0).abs().max(1.0);
        Self {
            offset: 0.0,
            threshold: safe_threshold,
            direction: DismissDirection::Settled,
        }
    }

    /// Accumulates a horizontal drag delta `dx` in logical pixels.
    pub fn on_drag(&mut self, dx: f32) {
        if !dx.is_finite() {
            return;
        }
        self.offset += dx;
    }

    /// Evaluates whether [`Self::offset`] crossed `±threshold`, updating [`Self::direction`]
    /// and snapping [`Self::offset`] to the committed edge or back to `0.0`.
    pub fn settle(&mut self) -> DismissDirection {
        if self.offset >= self.threshold {
            self.direction = DismissDirection::StartToEnd;
            self.offset = self.threshold;
        } else if self.offset <= -self.threshold {
            self.direction = DismissDirection::EndToStart;
            self.offset = -self.threshold;
        } else {
            self.direction = DismissDirection::Settled;
            self.offset = 0.0;
        }
        self.direction
    }

    /// Returns normalized swipe progress in `0.0..=1.0` toward the dismissal threshold.
    #[must_use]
    pub fn progress(&self) -> f32 {
        (self.offset.abs() / self.threshold.max(f32::EPSILON)).clamp(0.0, 1.0)
    }

    /// Returns `true` if the item has settled into a dismissed direction.
    #[must_use]
    pub fn is_dismissed(&self) -> bool {
        self.direction != DismissDirection::Settled
    }

    /// Resets the item back to [`DismissDirection::Settled`] with zero offset.
    pub fn reset(&mut self) {
        self.offset = 0.0;
        self.direction = DismissDirection::Settled;
    }
}

/// Declarative Jetpack Compose `SwipeToDismissBox` layering a revealable `background` behind
/// swipeable `content`.
#[must_use]
pub fn swipe_to_dismiss_box(
    theme: &ThemeTokens,
    state: &SwipeToDismissState,
    background: impl View + 'static,
    content: impl View + 'static,
) -> impl View {
    let progress = state.progress();
    let shift = state.offset.clamp(-state.threshold, state.threshold);
    let left_pad = shift.max(0.0);
    let right_pad = (-shift).max(0.0);
    let content_opacity = (1.0 - progress * 0.35).clamp(0.25, 1.0);

    let bg_tint = if state.offset >= 0.0 {
        with_alpha(theme.success(), 0.14 + progress * 0.24)
    } else {
        with_alpha(theme.danger(), 0.14 + progress * 0.24)
    };

    zstack()
        .push(
            container(background)
                .background(bg_tint)
                .rounded(theme.radius_md())
                .fill_width(),
        )
        .push(
            container(content)
                .pad_edges(0.0, right_pad, 0.0, left_pad)
                .opacity(content_opacity)
                .fill_width(),
        )
        .clip()
        .fill_width()
}

// ============================================================================
// PullToRefreshState + pull_to_refresh_box
// ============================================================================

/// Gesture state for Jetpack Compose-style [`pull_to_refresh_box`].
#[derive(Debug, Clone, PartialEq)]
pub struct PullToRefreshState {
    /// Current downward pull distance in logical pixels.
    pub pull_distance: f32,
    /// Pull distance required to trigger a refresh on [`Self::release`].
    pub threshold: f32,
    /// Whether an asynchronous refresh operation is currently active.
    pub refreshing: bool,
}

impl PullToRefreshState {
    /// Creates a new idle [`PullToRefreshState`] with trigger `threshold` in logical pixels.
    #[must_use]
    pub fn new(threshold: f32) -> Self {
        let safe_threshold = sanitize_finite(threshold, 80.0).abs().max(1.0);
        Self {
            pull_distance: 0.0,
            threshold: safe_threshold,
            refreshing: false,
        }
    }

    /// Accumulates a vertical pull delta `dy` (positive = pulling down), clamped to
    /// `0.0..=(threshold * 2.0)`. Ignored while [`Self::refreshing`] is `true`.
    pub fn on_pull(&mut self, dy: f32) {
        if self.refreshing || !dy.is_finite() {
            return;
        }
        self.pull_distance = (self.pull_distance + dy).clamp(0.0, self.threshold * 2.0);
    }

    /// Handles gesture release: triggers refresh and returns `true` when
    /// `pull_distance >= threshold`, otherwise snaps back to `0.0` and returns `false`.
    pub fn release(&mut self) -> bool {
        if self.refreshing {
            return true;
        }
        if self.pull_distance >= self.threshold {
            self.refreshing = true;
            self.pull_distance = self.threshold;
            true
        } else {
            self.pull_distance = 0.0;
            false
        }
    }

    /// Returns normalized pull progress in `0.0..=1.0` (`1.0` while refreshing).
    #[must_use]
    pub fn progress(&self) -> f32 {
        if self.refreshing {
            1.0
        } else {
            (self.pull_distance / self.threshold.max(f32::EPSILON)).clamp(0.0, 1.0)
        }
    }

    /// Marks the active refresh as complete and collapses the pull indicator.
    pub fn finish_refresh(&mut self) {
        self.refreshing = false;
        self.pull_distance = 0.0;
    }
}

/// Declarative Jetpack Compose `PullToRefreshBox` displaying a top refresh indicator pill
/// above `content` while pulling or refreshing.
#[must_use]
pub fn pull_to_refresh_box(
    theme: &ThemeTokens,
    state: &PullToRefreshState,
    content: impl View + 'static,
) -> impl View {
    let progress = state.progress();
    let show_indicator = state.refreshing || state.pull_distance > 0.5;
    let label = if state.refreshing {
        "Refreshing..."
    } else if progress >= 1.0 {
        "Release to refresh"
    } else {
        "Pull to refresh"
    };

    let indicator_pill = container(
        row![8.0;
            circular_progress(progress).size(16.0).stroke_width(2.0),
            txt!("{}", label).font_size(11.5).semibold(),
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(12.0, 6.0)
    .rounded(theme.radius_pill())
    .background(theme.surface)
    .border(1.0, with_alpha(theme.accent, 0.35))
    .shadow(10.0, Color::rgba(0.0, 0.0, 0.0, 0.28));

    let indicator_slot = either_view(
        show_indicator,
        move || {
            row![0.0; spacer(), indicator_pill, spacer()]
                .pad_edges(6.0, 0.0, 6.0, 0.0)
                .fill_width()
        },
        || container(spacer()).height(0.0).fill_width(),
    );

    col![0.0;
        indicator_slot,
        content,
    ]
    .fill_width()
}

// ============================================================================
// TopAppBarScrollBehavior + top_app_bar / bottom_app_bar
// ============================================================================

/// Material 3 / Jetpack Compose scroll collapse policy for [`top_app_bar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TopAppBarScrollBehavior {
    /// Bar stays pinned at full height and elevates visually when content scrolls underneath.
    #[default]
    Pinned,
    /// Bar collapses completely out of view as `scroll_y` approaches `max_offset`.
    EnterAlways,
    /// Bar shrinks from expanded height down to a compact pinned bar as `scroll_y` approaches `max_offset`.
    ExitUntilCollapsed,
}

impl TopAppBarScrollBehavior {
    /// Computes the normalized collapse fraction in `0.0..=1.0` for `scroll_y` over `max_offset`.
    ///
    /// [`Self::Pinned`] always returns `0.0`. Non-finite inputs or `max_offset <= 0.0` yield `0.0`.
    #[must_use]
    pub fn collapsed_fraction(self, scroll_y: f32, max_offset: f32) -> f32 {
        if !scroll_y.is_finite() || !max_offset.is_finite() || max_offset <= 0.0 {
            return 0.0;
        }
        let y = scroll_y.max(0.0);
        match self {
            Self::Pinned => 0.0,
            Self::EnterAlways | Self::ExitUntilCollapsed => (y / max_offset).clamp(0.0, 1.0),
        }
    }

    /// Returns `true` when scrolled content overlaps beneath the app bar.
    #[must_use]
    pub fn is_overlapped(self, scroll_y: f32) -> bool {
        scroll_y.is_finite() && scroll_y > 0.0
    }
}

/// Material 3 / Jetpack Compose `TopAppBar` responding to [`TopAppBarScrollBehavior`] and `scroll_y`.
#[must_use]
pub fn top_app_bar(
    theme: &ThemeTokens,
    title: &str,
    nav_icon: Option<impl View + 'static>,
    actions: impl View + 'static,
    behavior: TopAppBarScrollBehavior,
    scroll_y: f32,
) -> impl View {
    const MAX_COLLAPSE_OFFSET: f32 = 64.0;
    let collapsed = behavior.collapsed_fraction(scroll_y, MAX_COLLAPSE_OFFSET);
    let overlapped = behavior.is_overlapped(scroll_y);

    let (bar_height, title_size, bar_opacity) = match behavior {
        TopAppBarScrollBehavior::Pinned => (56.0, 18.0, 1.0),
        TopAppBarScrollBehavior::EnterAlways => {
            (56.0 * (1.0 - collapsed), 18.0, (1.0 - collapsed).clamp(0.0, 1.0))
        }
        TopAppBarScrollBehavior::ExitUntilCollapsed => {
            (88.0 - 32.0 * collapsed, 22.0 - 6.0 * collapsed, 1.0)
        }
    };

    let bg = if overlapped {
        with_alpha(theme.surface, 0.96)
    } else {
        theme.surface
    };

    let mut inner = hstack(12.0);
    if let Some(nav) = nav_icon {
        inner = inner.push(nav);
    }
    inner = inner
        .push(txt!("{}", title).font_size(title_size).bold())
        .push(spacer())
        .push(actions);

    let bar = container(
        inner
            .align_items(CrossAlign::Center)
            .pad_xy(16.0, 0.0)
            .fill_width(),
    )
    .height(bar_height)
    .background(bg)
    .opacity(bar_opacity)
    .clip()
    .fill_width();

    col![0.0;
        bar,
        divider(),
    ]
    .fill_width()
}

/// Material 3 / Jetpack Compose `BottomAppBar` with leading `actions` and an optional trailing `fab`.
#[must_use]
pub fn bottom_app_bar(
    theme: &ThemeTokens,
    actions: impl View + 'static,
    fab: Option<impl View + 'static>,
) -> impl View {
    let mut inner = hstack(12.0).push(actions).push(spacer());
    if let Some(fab_view) = fab {
        inner = inner.push(fab_view);
    }

    col![0.0;
        divider(),
        container(
            inner
                .align_items(CrossAlign::Center)
                .fill_width(),
        )
        .pad_xy(16.0, 10.0)
        .background(theme.surface)
        .shadow(12.0, Color::rgba(0.0, 0.0, 0.0, 0.25))
        .fill_width(),
    ]
    .fill_width()
}

