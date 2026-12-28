#![forbid(unsafe_code)]
//! Opt-in Jetpack Compose & Material 3-inspired interactive gesture containers and app bars:
//! [`AnchoredDraggableState`], [`PagerState`] (`horizontal_pager`, `vertical_pager`),
//! [`SwipeToDismissState`] (`swipe_to_dismiss_box`), [`PullToRefreshState`]
//! (`pull_to_refresh_box`), and [`TopAppBarScrollBehavior`] (`top_app_bar`, `bottom_app_bar`).

use crate::prelude::*;

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a)
}

fn sanitize_finite(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

// ============================================================================
// AnchoredDraggableState
// ============================================================================

/// Shared underlying gesture state primitive for drawers, bottom sheets, and swipeable cards.
///
/// Tracks a continuous pixel `offset` bounded by a set of discrete `(T, f32)` anchor positions
/// and resolves velocity-aware snapping between anchors.
#[derive(Debug, Clone, PartialEq)]
pub struct AnchoredDraggableState<T: Clone + PartialEq> {
    /// Discrete `(state_value, pixel_offset)` anchors.
    pub anchors: Vec<(T, f32)>,
    /// Current continuous drag offset in logical pixels.
    pub offset: f32,
    /// Last settled discrete anchor value.
    pub current_value: T,
}

impl<T: Clone + PartialEq> AnchoredDraggableState<T> {
    /// Creates a new [`AnchoredDraggableState`] positioned at the anchor matching `initial_value`
    /// (or `0.0` if no anchor matches).
    #[must_use]
    pub fn new(initial_value: T, anchors: Vec<(T, f32)>) -> Self {
        let sanitized: Vec<(T, f32)> = anchors
            .into_iter()
            .map(|(v, pos)| (v, sanitize_finite(pos, 0.0)))
            .collect();
        let initial_offset = sanitized
            .iter()
            .find(|(v, _)| *v == initial_value)
            .map(|(_, pos)| *pos)
            .unwrap_or(0.0);
        Self {
            anchors: sanitized,
            offset: initial_offset,
            current_value: initial_value,
        }
    }

    /// Returns the pixel position of `value` if it exists in [`Self::anchors`].
    #[must_use]
    pub fn position_of(&self, value: &T) -> Option<f32> {
        self.anchors
            .iter()
            .find(|(v, _)| v == value)
            .map(|(_, pos)| *pos)
    }

    /// Returns `(min_offset, max_offset)` across all configured anchors, if non-empty.
    #[must_use]
    pub fn bounds(&self) -> Option<(f32, f32)> {
        let mut iter = self.anchors.iter().map(|(_, pos)| *pos);
        let first = iter.next()?;
        let (min_p, max_p) = iter.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        Some((min_p, max_p))
    }

    /// Applies a raw pixel drag delta `dx`, clamping [`Self::offset`] to anchor bounds,
    /// and returns the actual consumed delta.
    pub fn dispatch_raw_delta(&mut self, dx: f32) -> f32 {
        if !dx.is_finite() {
            return 0.0;
        }
        let prev = self.offset;
        let next = prev + dx;
        self.offset = match self.bounds() {
            Some((lo, hi)) => next.clamp(lo, hi),
            None => next,
        };
        self.offset - prev
    }

    /// Snaps to a target anchor based on release `velocity` and `velocity_threshold`.
    ///
    /// - If `velocity >= threshold` (positive fling), snaps to the nearest anchor strictly ahead
    ///   of [`Self::offset`] (or the maximum anchor if already at/past it).
    /// - If `velocity <= -threshold` (negative fling), snaps to the nearest anchor strictly behind
    ///   [`Self::offset`] (or the minimum anchor if already at/before it).
    /// - Otherwise, snaps to the geometrically nearest anchor.
    pub fn settle(&mut self, velocity: f32, velocity_threshold: f32) -> T {
        if self.anchors.is_empty() {
            return self.current_value.clone();
        }

        let vel = sanitize_finite(velocity, 0.0);
        let threshold = sanitize_finite(velocity_threshold, 0.0).abs();

        let target = if vel > 0.0 && vel >= threshold {
            self.anchors
                .iter()
                .filter(|(_, pos)| *pos > self.offset)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .or_else(|| self.anchors.iter().max_by(|a, b| a.1.total_cmp(&b.1)))
        } else if vel < 0.0 && -vel >= threshold {
            self.anchors
                .iter()
                .filter(|(_, pos)| *pos < self.offset)
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .or_else(|| self.anchors.iter().min_by(|a, b| a.1.total_cmp(&b.1)))
        } else {
            self.anchors.iter().min_by(|a, b| {
                (a.1 - self.offset)
                    .abs()
                    .total_cmp(&(b.1 - self.offset).abs())
            })
        };

        if let Some((val, pos)) = target {
            self.offset = *pos;
            self.current_value = val.clone();
        }
        self.current_value.clone()
    }

    /// Returns normalized transition progress in `0.0..=1.0` from anchor `from` to anchor `to`.
    #[must_use]
    pub fn progress_between(&self, from: &T, to: &T) -> f32 {
        let (Some(pos_from), Some(pos_to)) = (self.position_of(from), self.position_of(to)) else {
            return 0.0;
        };
        let span = pos_to - pos_from;
        if span.abs() <= f32::EPSILON {
            return if self.current_value == *to { 1.0 } else { 0.0 };
        }
        ((self.offset - pos_from) / span).clamp(0.0, 1.0)
    }

    /// Immediately snaps to `value` if it exists in [`Self::anchors`].
    pub fn snap_to(&mut self, value: T) -> bool {
        if let Some(pos) = self.position_of(&value) {
            self.offset = pos;
            self.current_value = value;
            true
        } else {
            false
        }
    }
}

// ============================================================================
// PagerState + horizontal_pager / vertical_pager
// ============================================================================

/// Default fling velocity threshold in logical pixels per second for [`PagerState::settle_fling`].
pub const PAGER_FLING_VELOCITY_THRESHOLD: f32 = 400.0;

/// Jetpack Compose-inspired state holder for [`horizontal_pager`] and [`vertical_pager`].
///
/// Sign convention matches natural touch scrolling: dragging backward along the axis
/// (`delta_px < 0.0`, e.g. swiping left/up) advances toward `current_page + 1` (positive
/// `offset_fraction`), while dragging forward (`delta_px > 0.0`) moves toward `current_page - 1`.
#[derive(Debug, Clone, PartialEq)]
pub struct PagerState {
    /// Zero-based index of the currently active page.
    pub current_page: usize,
    /// Total number of pages managed by this pager.
    pub page_count: usize,
    /// Fractional drag offset relative to [`Self::current_page`] in `(-1.0, 1.0)`.
    pub offset_fraction: f32,
}

impl PagerState {
    /// Creates a new [`PagerState`] with `page_count` pages, clamping `initial_page` to bounds.
    #[must_use]
    pub fn new(page_count: usize, initial_page: usize) -> Self {
        let current_page = if page_count == 0 {
            0
        } else {
            initial_page.min(page_count - 1)
        };
        Self {
            current_page,
            page_count,
            offset_fraction: 0.0,
        }
    }

    /// Applies a pointer drag of `delta_px` across a viewport of `page_extent_px`,
    /// rolling pages when crossing full-page boundaries and clamping at the first/last page.
    pub fn drag_by(&mut self, delta_px: f32, page_extent_px: f32) {
        if self.page_count <= 1
            || !delta_px.is_finite()
            || !page_extent_px.is_finite()
            || page_extent_px <= f32::EPSILON
        {
            self.offset_fraction = 0.0;
            return;
        }

        let last = self.page_count - 1;
        let total = (self.current_page as f32 + self.offset_fraction - delta_px / page_extent_px)
            .clamp(0.0, last as f32);

        let whole = total.floor() as usize;
        let frac = total - whole as f32;

        if whole >= last {
            self.current_page = last;
            self.offset_fraction = 0.0;
        } else {
            self.current_page = whole;
            self.offset_fraction = frac;
        }
    }

    /// Settles the pager after a drag release using `velocity_px_per_s` (negative = fling to next
    /// page, positive = fling to previous page) and returns the settled page index.
    pub fn settle_fling(&mut self, velocity_px_per_s: f32) -> usize {
        if self.page_count <= 1 {
            self.current_page = 0;
            self.offset_fraction = 0.0;
            return 0;
        }

        let last = self.page_count - 1;
        let vel = sanitize_finite(velocity_px_per_s, 0.0);

        if vel <= -PAGER_FLING_VELOCITY_THRESHOLD {
            self.current_page = (self.current_page + 1).min(last);
        } else if vel >= PAGER_FLING_VELOCITY_THRESHOLD {
            self.current_page = self.current_page.saturating_sub(1);
        } else if self.offset_fraction >= 0.5 {
            self.current_page = (self.current_page + 1).min(last);
        } else if self.offset_fraction <= -0.5 {
            self.current_page = self.current_page.saturating_sub(1);
        }

        self.offset_fraction = 0.0;
        self.current_page
    }

    /// Jumps directly to `page` (clamped to `0..page_count`), resetting [`Self::offset_fraction`].
    pub fn scroll_to_page(&mut self, page: usize) -> usize {
        if self.page_count == 0 {
            self.current_page = 0;
        } else {
            self.current_page = page.min(self.page_count - 1);
        }
        self.offset_fraction = 0.0;
        self.current_page
    }
}

fn pager_indicator_dot(theme: &ThemeTokens, active: bool, horizontal: bool) -> impl View {
    let (w, h) = match (active, horizontal) {
        (true, true) => (18.0, 6.0),
        (true, false) => (6.0, 18.0),
        (false, _) => (6.0, 6.0),
    };
    let color = if active {
        theme.accent
    } else {
        with_alpha(theme.foreground, 0.25)
    };
    container(spacer())
        .size(w, h)
        .rounded(theme.radius_pill())
        .background(color)
}

/// Declarative Jetpack Compose `HorizontalPager` wrapper showing the active page with a centered
/// bottom row of page indicator dots.
#[must_use]
pub fn horizontal_pager<V: View + 'static>(
    theme: &ThemeTokens,
    state: &PagerState,
    pages: Vec<V>,
) -> impl View {
    let count = state.page_count.max(pages.len());
    let active = if count == 0 {
        0
    } else {
        state.current_page.min(count - 1)
    };

    let active_view = pages.into_iter().nth(active);
    let body = either_view(
        active_view.is_some(),
        move || {
            container(active_view.expect("checked is_some"))
                .clip()
                .fill_width()
        },
        || container(spacer()).height(0.0).fill_width(),
    );

    let mut dots = hstack(6.0);
    for idx in 0..count {
        dots = dots.push(pager_indicator_dot(theme, idx == active, true));
    }

    col![10.0;
        body,
        row![0.0;
            spacer(),
            dots.align_items(CrossAlign::Center),
            spacer(),
        ]
        .fill_width(),
    ]
    .fill_width()
}

/// Declarative Jetpack Compose `VerticalPager` wrapper showing the active page alongside a
/// vertically centered column of page indicator dots.
#[must_use]
pub fn vertical_pager<V: View + 'static>(
    theme: &ThemeTokens,
    state: &PagerState,
    pages: Vec<V>,
) -> impl View {
    let count = state.page_count.max(pages.len());
    let active = if count == 0 {
        0
    } else {
        state.current_page.min(count - 1)
    };

    let active_view = pages.into_iter().nth(active);
    let body = either_view(
        active_view.is_some(),
        move || {
            container(active_view.expect("checked is_some"))
                .clip()
                .flex_grow(1.0)
        },
        || container(spacer()).height(0.0).flex_grow(1.0),
    );

    let mut dots = vstack(6.0);
    for idx in 0..count {
        dots = dots.push(pager_indicator_dot(theme, idx == active, false));
    }

    row![10.0;
        body,
        col![0.0;
            spacer(),
            dots.align_items(CrossAlign::Center),
            spacer(),
        ],
    ]
    .align_items(CrossAlign::Center)
    .fill_width()
}

// ============================================================================
// DismissDirection + SwipeToDismissState + swipe_to_dismiss_box
// ============================================================================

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

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport() -> Constraints {
        Constraints {
            max_width: 960.0,
            max_height: 640.0,
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum SheetDetent {
        Hidden,
        Half,
        Expanded,
    }

    #[test]
    fn anchored_draggable_velocity_snapping_and_progress() {
        let mut state = AnchoredDraggableState::new(
            SheetDetent::Hidden,
            vec![
                (SheetDetent::Hidden, 0.0),
                (SheetDetent::Half, 200.0),
                (SheetDetent::Expanded, 500.0),
            ],
        );
        assert_eq!(state.offset, 0.0);

        // Drag halfway toward Half and check progress_between.
        let consumed = state.dispatch_raw_delta(100.0);
        assert_eq!(consumed, 100.0);
        assert!((state.progress_between(&SheetDetent::Hidden, &SheetDetent::Half) - 0.5).abs() < 1e-4);

        // Fast forward fling snaps ahead to Half even if closer to Hidden.
        state.dispatch_raw_delta(-60.0); // offset = 40.0
        assert_eq!(state.settle(600.0, 300.0), SheetDetent::Half);
        assert_eq!(state.offset, 200.0);

        // Fast forward fling from Half snaps to Expanded.
        assert_eq!(state.settle(450.0, 300.0), SheetDetent::Expanded);
        assert_eq!(state.offset, 500.0);

        // Delta past max bound clamps cleanly.
        assert_eq!(state.dispatch_raw_delta(200.0), 0.0);
        assert_eq!(state.offset, 500.0);

        // Fast backward fling snaps back to Half.
        assert_eq!(state.settle(-500.0, 300.0), SheetDetent::Half);
        assert_eq!(state.offset, 200.0);

        // Slow release snaps to nearest anchor.
        state.dispatch_raw_delta(-120.0); // offset = 80.0 (closer to 0.0 than 200.0)
        assert_eq!(state.settle(50.0, 300.0), SheetDetent::Hidden);
        assert_eq!(state.offset, 0.0);

        // Direct programmatic snap_to updates both value and offset.
        assert!(state.snap_to(SheetDetent::Expanded));
        assert_eq!(state.current_value, SheetDetent::Expanded);
        assert_eq!(state.offset, 500.0);
    }

    #[test]
    fn pager_state_drag_fling_and_bounds_clamping() {
        let mut pager = PagerState::new(3, 0);

        // Dragging right at page 0 clamps at 0.
        pager.drag_by(120.0, 400.0);
        assert_eq!(pager.current_page, 0);
        assert_eq!(pager.offset_fraction, 0.0);

        // Drag 30% left -> slow release snaps back to page 0.
        pager.drag_by(-120.0, 400.0);
        assert!((pager.offset_fraction - 0.3).abs() < 1e-4);
        assert_eq!(pager.settle_fling(0.0), 0);
        assert_eq!(pager.offset_fraction, 0.0);

        // Drag 60% left -> slow release advances to page 1.
        pager.drag_by(-240.0, 400.0);
        assert_eq!(pager.settle_fling(0.0), 1);

        // Fast left fling advances to page 2.
        assert_eq!(pager.settle_fling(-600.0), 2);
        // Further left drag/fling clamps at last page (2).
        pager.drag_by(-200.0, 400.0);
        assert_eq!(pager.current_page, 2);
        assert_eq!(pager.offset_fraction, 0.0);
        assert_eq!(pager.settle_fling(-800.0), 2);

        // Fast right fling retreats to page 1; scroll_to_page clamps out-of-range.
        assert_eq!(pager.settle_fling(500.0), 1);
        assert_eq!(pager.scroll_to_page(99), 2);
        assert_eq!(pager.scroll_to_page(0), 0);
    }

    #[test]
    fn swipe_to_dismiss_threshold_and_reset() {
        let mut state = SwipeToDismissState::new(100.0);
        state.on_drag(40.0);
        assert!((state.progress() - 0.4).abs() < 1e-4);
        // Sub-threshold settles back to 0.
        assert_eq!(state.settle(), DismissDirection::Settled);
        assert_eq!(state.offset, 0.0);
        assert!(!state.is_dismissed());

        // Crossing positive threshold commits StartToEnd.
        state.on_drag(115.0);
        assert_eq!(state.settle(), DismissDirection::StartToEnd);
        assert!(state.is_dismissed());
        assert_eq!(state.offset, 100.0);

        // Reset restores resting state; negative threshold commits EndToStart.
        state.reset();
        assert_eq!(state.direction, DismissDirection::Settled);
        assert_eq!(state.offset, 0.0);
        state.on_drag(-105.0);
        assert_eq!(state.settle(), DismissDirection::EndToStart);
        assert_eq!(state.offset, -100.0);
    }

    #[test]
    fn pull_to_refresh_trigger_and_finish() {
        let mut state = PullToRefreshState::new(80.0);
        assert_eq!(state.progress(), 0.0);

        // Sub-threshold pull does not trigger refresh on release.
        state.on_pull(40.0);
        assert!((state.progress() - 0.5).abs() < 1e-4);
        assert!(!state.release());
        assert_eq!(state.pull_distance, 0.0);
        assert!(!state.refreshing);

        // Pulling past threshold triggers refresh and locks progress at 1.0.
        state.on_pull(100.0);
        assert_eq!(state.progress(), 1.0);
        assert!(state.release());
        assert!(state.refreshing);
        assert_eq!(state.pull_distance, 80.0);

        // Additional pulls while refreshing are ignored until finish_refresh.
        state.on_pull(50.0);
        assert_eq!(state.pull_distance, 80.0);

        state.finish_refresh();
        assert!(!state.refreshing);
        assert_eq!(state.pull_distance, 0.0);
        assert_eq!(state.progress(), 0.0);
    }

    #[test]
    fn top_app_bar_scroll_behavior_collapse_math() {
        assert_eq!(TopAppBarScrollBehavior::Pinned.collapsed_fraction(0.0, 64.0), 0.0);
        assert_eq!(TopAppBarScrollBehavior::Pinned.collapsed_fraction(200.0, 64.0), 0.0);

        assert!((TopAppBarScrollBehavior::EnterAlways.collapsed_fraction(32.0, 64.0) - 0.5).abs() < 1e-4);
        assert_eq!(TopAppBarScrollBehavior::EnterAlways.collapsed_fraction(120.0, 64.0), 1.0);
        assert_eq!(TopAppBarScrollBehavior::EnterAlways.collapsed_fraction(-20.0, 64.0), 0.0);

        assert!((TopAppBarScrollBehavior::ExitUntilCollapsed.collapsed_fraction(16.0, 64.0) - 0.25).abs() < 1e-4);
        assert_eq!(TopAppBarScrollBehavior::ExitUntilCollapsed.collapsed_fraction(64.0, 64.0), 1.0);

        // Edge cases: zero max_offset or NaN inputs sanitize cleanly to 0.0.
        assert_eq!(TopAppBarScrollBehavior::EnterAlways.collapsed_fraction(50.0, 0.0), 0.0);
        assert_eq!(TopAppBarScrollBehavior::ExitUntilCollapsed.collapsed_fraction(f32::NAN, 64.0), 0.0);
    }

    #[test]
    fn top_and_bottom_app_bars_render() {
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(
            col![8.0;
                top_app_bar(
                    &theme,
                    "Library",
                    Some(icon("menu", 18.0)),
                    button("Search"),
                    TopAppBarScrollBehavior::Pinned,
                    24.0,
                ),
                top_app_bar(
                    &theme,
                    "Discover",
                    None::<Icon>,
                    button("Filter"),
                    TopAppBarScrollBehavior::ExitUntilCollapsed,
                    32.0,
                ),
                top_app_bar(
                    &theme,
                    "Hidden Bar",
                    None::<Icon>,
                    spacer(),
                    TopAppBarScrollBehavior::EnterAlways,
                    64.0,
                ),
                bottom_app_bar(
                    &theme,
                    row![8.0; icon("home", 18.0), icon("search", 18.0)],
                    Some(button("New").style(ButtonStyle::Primary)),
                ),
            ],
            viewport(),
        );
        assert!(!app.display_list().commands.is_empty());
    }

    #[test]
    fn horizontal_and_vertical_pagers_render() {
        let theme = ThemeTokens::dark();
        let h_state = PagerState::new(3, 1);
        let v_state = PagerState::new(2, 0);
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(
            col![12.0;
                horizontal_pager(
                    &theme,
                    &h_state,
                    vec![text("Page 1"), text("Page 2"), text("Page 3")],
                ),
                vertical_pager(
                    &theme,
                    &v_state,
                    vec![text("Slide A"), text("Slide B")],
                ),
            ],
            viewport(),
        );
        assert!(!app.display_list().commands.is_empty());
    }

    #[test]
    fn swipe_to_dismiss_and_pull_to_refresh_boxes_render() {
        let theme = ThemeTokens::dark();
        let mut swipe_state = SwipeToDismissState::new(100.0);
        swipe_state.on_drag(-45.0);

        let mut refresh_state = PullToRefreshState::new(80.0);
        refresh_state.on_pull(60.0);

        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(
            col![12.0;
                swipe_to_dismiss_box(
                    &theme,
                    &swipe_state,
                    text("Archive"),
                    text("Swipeable item"),
                ),
                pull_to_refresh_box(
                    &theme,
                    &refresh_state,
                    col![6.0; text("Row 1"), text("Row 2")],
                ),
            ],
            viewport(),
        );
        assert!(!app.display_list().commands.is_empty());
    }
}
