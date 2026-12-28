#![forbid(unsafe_code)]
//! Opt-in Jetpack Compose & Material 3-inspired interactive gesture containers and app bars:
//! [`AnchoredDraggableState`], [`PagerState`] (`horizontal_pager`, `vertical_pager`),
//! [`SwipeToDismissState`] (`swipe_to_dismiss_box`), [`PullToRefreshState`]
//! (`pull_to_refresh_box`), and [`TopAppBarScrollBehavior`] (`top_app_bar`, `bottom_app_bar`).

mod containers;
pub use containers::*;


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


#[cfg(test)]
mod tests;
