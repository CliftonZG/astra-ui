#![forbid(unsafe_code)]
//! Opt-in Jetpack Compose-inspired layout and measurement primitives:
//! - [`BoxConstraintsScope`] & [`box_with_constraints`] for responsive breakpoint layouts.
//! - [`FlowConfig`], [`FlowOverflow`], [`flow_row_items`], and [`flow_column_items`] for
//!   wrapped row/column flow layouts with optional `"+N more"` overflow chips.
//! - [`StickyHeaderState`], [`resolve_sticky_header`], and [`sticky_header_section`] for
//!   scroll-pinned section headers with smooth push-out transitions.
//! - [`BaselineAlignMode`], [`compute_baseline_offsets`], and [`baseline_aligned_row`] for
//!   aligning mixed-size typography runs along a shared baseline.


use crate::prelude::*;
use astra_style_layout::{Color, Constraints, ThemeTokens};
use std::ops::Range;

/// Material 3 / Jetpack Compose compact-to-medium width breakpoint (600 lp).
const MEDIUM_BREAKPOINT_LP: f32 = 600.0;
/// Material 3 / Jetpack Compose medium-to-expanded width breakpoint (840 lp).
const EXPANDED_BREAKPOINT_LP: f32 = 840.0;

/// Typical Latin/UI ascent ratio relative to font size for first-baseline alignment.
const FIRST_BASELINE_RATIO: f32 = 0.8;
/// Effective last-baseline depth relative to font size (`line_height - descent`).
const LAST_BASELINE_RATIO: f32 = 1.0;

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a)
}

/// Incoming layout bounds passed to [`box_with_constraints`] builders, mirroring
/// Jetpack Compose's `BoxWithConstraintsScope` and Material 3 window size classes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxConstraintsScope {
    /// Maximum available width in logical pixels.
    pub max_width: f32,
    /// Maximum available height in logical pixels.
    pub max_height: f32,
}

impl BoxConstraintsScope {
    /// Creates a scope from layout [`Constraints`], clamping negative bounds to zero.
    #[must_use]
    pub fn from_constraints(constraints: Constraints) -> Self {
        Self {
            max_width: constraints.max_width.max(0.0),
            max_height: constraints.max_height.max(0.0),
        }
    }

    /// Returns `true` for compact viewports (`max_width < 600.0`).
    #[must_use]
    pub fn is_compact(&self) -> bool {
        self.max_width < MEDIUM_BREAKPOINT_LP
    }

    /// Returns `true` for medium viewports (`600.0 <= max_width < 840.0`).
    #[must_use]
    pub fn is_medium(&self) -> bool {
        self.max_width >= MEDIUM_BREAKPOINT_LP && self.max_width < EXPANDED_BREAKPOINT_LP
    }

    /// Returns `true` for expanded viewports (`max_width >= 840.0`).
    #[must_use]
    pub fn is_expanded(&self) -> bool {
        self.max_width >= EXPANDED_BREAKPOINT_LP
    }
}

impl From<Constraints> for BoxConstraintsScope {
    fn from(constraints: Constraints) -> Self {
        Self::from_constraints(constraints)
    }
}

/// Jetpack Compose `BoxWithConstraints`: evaluates `builder` with a [`BoxConstraintsScope`]
/// derived from `constraints` so callers can branch on available dimensions or breakpoints.
#[must_use]
pub fn box_with_constraints<V: View>(
    constraints: Constraints,
    builder: impl FnOnce(BoxConstraintsScope) -> V,
) -> V {
    builder(BoxConstraintsScope::from_constraints(constraints))
}

/// Overflow handling strategy when a flow layout exceeds `max_lines`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlowOverflow {
    /// Silently omit items that exceed the configured line capacity.
    #[default]
    Clip,
    /// Append a `"+N more"` indicator chip showing how many items were omitted.
    ExpandIndicator,
}

/// Configuration for [`flow_row_items`] and [`flow_column_items`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlowConfig {
    /// Horizontal gap between adjacent items or columns in logical pixels.
    pub horizontal_spacing: f32,
    /// Vertical gap between adjacent rows or stacked items in logical pixels.
    pub vertical_spacing: f32,
    /// Optional cap on items placed in a single row (for flow rows) or column (for flow columns).
    pub max_items_per_line: Option<usize>,
    /// Optional cap on total wrapped rows or columns before applying [`FlowOverflow`].
    pub max_lines: Option<usize>,
    /// Behavior when items exceed `max_lines * max_items_per_line`.
    pub overflow: FlowOverflow,
}

impl Default for FlowConfig {
    fn default() -> Self {
        Self {
            horizontal_spacing: 8.0,
            vertical_spacing: 8.0,
            max_items_per_line: None,
            max_lines: None,
            overflow: FlowOverflow::Clip,
        }
    }
}

/// Pure line-partitioning result for a sequence of flow items.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FlowPartition {
    lines: Vec<Range<usize>>,
    overflow_count: usize,
}

fn partition_flow_items(total_items: usize, config: FlowConfig) -> FlowPartition {
    if total_items == 0 {
        return FlowPartition {
            lines: Vec::new(),
            overflow_count: 0,
        };
    }

    if config.max_lines == Some(0) || config.max_items_per_line == Some(0) {
        return FlowPartition {
            lines: Vec::new(),
            overflow_count: total_items,
        };
    }

    let per_line = config.max_items_per_line.unwrap_or(total_items);
    let max_visible = config
        .max_lines
        .map_or(total_items, |lines| lines.saturating_mul(per_line))
        .min(total_items);

    let mut lines = Vec::new();
    let mut start = 0;
    while start < max_visible {
        let end = (start + per_line).min(max_visible);
        lines.push(start..end);
        start = end;
    }

    FlowPartition {
        lines,
        overflow_count: total_items.saturating_sub(max_visible),
    }
}

fn overflow_indicator_chip(theme: &ThemeTokens, count: usize) -> impl View {
    container(
        txt!("+{} more", count)
            .font_size(11.5)
            .semibold()
            .color(theme.accent),
    )
    .pad_xy(10.0, 4.0)
    .rounded(theme.radius_pill())
    .background(with_alpha(theme.accent, 0.14))
    .border(1.0, with_alpha(theme.accent, 0.36))
}

/// Jetpack Compose `FlowRow`: partitions `items` into wrapped horizontal rows according to
/// `config`, optionally appending a `"+N more"` chip when [`FlowOverflow::ExpandIndicator`]
/// is active and items exceed capacity.
#[must_use]
pub fn flow_row_items<V: View + 'static>(
    theme: &ThemeTokens,
    config: FlowConfig,
    items: Vec<V>,
) -> impl View {
    let partition = partition_flow_items(items.len(), config);
    let h_gap = config.horizontal_spacing.max(0.0);
    let v_gap = config.vertical_spacing.max(0.0);
    let show_indicator =
        config.overflow == FlowOverflow::ExpandIndicator && partition.overflow_count > 0;

    let mut iter = items.into_iter();
    let mut outer = vstack(v_gap);
    let last_line_idx = partition.lines.len().saturating_sub(1);

    for (line_idx, range) in partition.lines.iter().enumerate() {
        let mut row_view = hstack(h_gap).align_items(CrossAlign::Center);
        for item in iter.by_ref().take(range.len()) {
            row_view = row_view.push(item);
        }
        if show_indicator && line_idx == last_line_idx {
            row_view = row_view.push(overflow_indicator_chip(theme, partition.overflow_count));
        }
        outer = outer.push(row_view);
    }

    if partition.lines.is_empty() && show_indicator {
        outer = outer.push(
            hstack(h_gap)
                .align_items(CrossAlign::Center)
                .push(overflow_indicator_chip(theme, partition.overflow_count)),
        );
    }

    outer
}

/// Jetpack Compose `FlowColumn`: partitions `items` into wrapped vertical columns according to
/// `config`, optionally appending a `"+N more"` chip when [`FlowOverflow::ExpandIndicator`]
/// is active and items exceed capacity.
#[must_use]
pub fn flow_column_items<V: View + 'static>(
    theme: &ThemeTokens,
    config: FlowConfig,
    items: Vec<V>,
) -> impl View {
    let partition = partition_flow_items(items.len(), config);
    let h_gap = config.horizontal_spacing.max(0.0);
    let v_gap = config.vertical_spacing.max(0.0);
    let show_indicator =
        config.overflow == FlowOverflow::ExpandIndicator && partition.overflow_count > 0;

    let mut iter = items.into_iter();
    let mut outer = hstack(h_gap).align_items(CrossAlign::Start);
    let last_col_idx = partition.lines.len().saturating_sub(1);

    for (col_idx, range) in partition.lines.iter().enumerate() {
        let mut col_view = vstack(v_gap);
        for item in iter.by_ref().take(range.len()) {
            col_view = col_view.push(item);
        }
        if show_indicator && col_idx == last_col_idx {
            col_view = col_view.push(overflow_indicator_chip(theme, partition.overflow_count));
        }
        outer = outer.push(col_view);
    }

    if partition.lines.is_empty() && show_indicator {
        outer = outer.push(
            vstack(v_gap).push(overflow_indicator_chip(theme, partition.overflow_count)),
        );
    }

    outer
}

/// Resolved sticky-header state for a scrolled list of sections.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StickyHeaderState {
    /// Index of the section header currently pinned at the viewport top, if any.
    pub active_index: Option<usize>,
    /// Vertical push offset in logical pixels (`0.0` when fully pinned, negative in
    /// `[-header_height, 0.0]` while the next section header pushes this one upward).
    pub push_offset_y: f32,
}

/// Resolves which section header is currently pinned at `scroll_y` and how far upward it is
/// being pushed by the approaching next section header.
///
/// `header_offsets` should be sorted in ascending scroll-coordinate order.
#[must_use]
pub fn resolve_sticky_header(
    scroll_y: f32,
    header_offsets: &[f32],
    header_height: f32,
) -> StickyHeaderState {
    let height = header_height.max(0.0);
    let Some(active_index) = header_offsets.iter().rposition(|&offset| offset <= scroll_y) else {
        return StickyHeaderState {
            active_index: None,
            push_offset_y: 0.0,
        };
    };

    let push_offset_y = header_offsets
        .get(active_index + 1)
        .filter(|&&next_offset| height > 0.0 && (next_offset - scroll_y) < height)
        .map_or(0.0, |&next_offset| {
            let distance = next_offset - scroll_y;
            (distance - height).clamp(-height, 0.0)
        });

    StickyHeaderState {
        active_index: Some(active_index),
        push_offset_y,
    }
}

/// Renders a sticky-header section with a clipped top header bar that smoothly compresses
/// upward as `push_offset_y` becomes negative, followed by `content`.
#[must_use]
pub fn sticky_header_section(
    theme: &ThemeTokens,
    title: &str,
    push_offset_y: f32,
    content: impl View + 'static,
) -> impl View {
    let push = push_offset_y.min(0.0);
    let top_pad = (10.0 + push).max(0.0);
    let bottom_pad = (10.0 + push * 0.5).max(0.0);

    let header_bar = container(
        row![8.0;
            container(spacer())
                .width(3.0)
                .height(14.0)
                .rounded(theme.radius_pill())
                .background(theme.accent),
            txt!("{}", title)
                .font_size(12.5)
                .bold()
                .color(theme.foreground),
            spacer(),
        ]
        .align_items(CrossAlign::Center)
        .fill_width(),
    )
    .pad_edges(top_pad, 14.0, bottom_pad, 14.0)
    .background(with_alpha(theme.surface, 0.94))
    .border(1.0, theme.border())
    .clip()
    .fill_width();

    col![0.0;
        header_bar,
        content,
    ]
    .fill_width()
}

/// Baseline alignment strategy for mixed-size text runs in a horizontal row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BaselineAlignMode {
    /// Align each run along its first typographic baseline (ascent).
    #[default]
    FirstBaseline,
    /// Align each run along its last typographic baseline (line-box bottom minus descent).
    LastBaseline,
}

fn baseline_depth(font_size: f32, mode: BaselineAlignMode) -> f32 {
    let size = font_size.max(0.0);
    match mode {
        BaselineAlignMode::FirstBaseline => size * FIRST_BASELINE_RATIO,
        BaselineAlignMode::LastBaseline => size * LAST_BASELINE_RATIO,
    }
}

/// Computes per-item top offsets (in logical pixels) that align text runs of varying
/// `font_sizes` onto a shared baseline under `mode`.
///
/// The tallest run receives an offset of `0.0`, and smaller runs receive positive top
/// offsets so `offset[i] + baseline_depth(font_sizes[i], mode)` is identical across all runs.
#[must_use]
pub fn compute_baseline_offsets(font_sizes: &[f32], mode: BaselineAlignMode) -> Vec<f32> {
    if font_sizes.is_empty() {
        return Vec::new();
    }

    let max_baseline = font_sizes
        .iter()
        .map(|&size| baseline_depth(size, mode))
        .fold(0.0_f32, f32::max);

    font_sizes
        .iter()
        .map(|&size| (max_baseline - baseline_depth(size, mode)).max(0.0))
        .collect()
}

/// Renders a horizontal row of `(font_size, text)` runs aligned along a shared baseline
/// computed via [`compute_baseline_offsets`].
#[must_use]
pub fn baseline_aligned_row(
    spacing: f32,
    items: &[(f32, &str)],
    mode: BaselineAlignMode,
) -> impl View {
    let font_sizes: Vec<f32> = items.iter().map(|&(size, _)| size).collect();
    let offsets = compute_baseline_offsets(&font_sizes, mode);

    let mut row_view = hstack(spacing.max(0.0)).align_items(CrossAlign::Start);
    for (&(font_size, label), top_offset) in items.iter().zip(offsets) {
        let run = container(txt!("{}", label).font_size(font_size.max(1.0)))
            .pad_edges(top_offset, 0.0, 0.0, 0.0);
        row_view = row_view.push(run);
    }

    row_view
}


#[cfg(test)]
mod tests;
