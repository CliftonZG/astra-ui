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
mod tests {
    use super::*;
    use astra_widgets::ViewNode;

    fn viewport(width: f32, height: f32) -> Constraints {
        Constraints {
            max_width: width,
            max_height: height,
        }
    }

    fn collect_labels(node: &ViewNode, out: &mut Vec<String>) {
        if let Some(label) = &node.label {
            out.push(label.to_string());
        }
        for child in &node.children {
            collect_labels(child, out);
        }
    }

    #[test]
    fn box_with_constraints_classifies_material_breakpoints() {
        let compact = BoxConstraintsScope::from_constraints(viewport(599.9, 800.0));
        assert!(compact.is_compact());
        assert!(!compact.is_medium());
        assert!(!compact.is_expanded());

        let medium_low = BoxConstraintsScope::from_constraints(viewport(600.0, 800.0));
        assert!(!medium_low.is_compact());
        assert!(medium_low.is_medium());
        assert!(!medium_low.is_expanded());

        let medium_high = BoxConstraintsScope::from_constraints(viewport(839.9, 800.0));
        assert!(medium_high.is_medium());
        assert!(!medium_high.is_expanded());

        let expanded = BoxConstraintsScope::from_constraints(viewport(840.0, 800.0));
        assert!(!expanded.is_compact());
        assert!(!expanded.is_medium());
        assert!(expanded.is_expanded());

        let chosen = box_with_constraints(viewport(920.0, 640.0), |scope| {
            let label = if scope.is_expanded() {
                "3-col"
            } else if scope.is_medium() {
                "2-col"
            } else {
                "1-col"
            };
            txt!("{}", label)
        });
        let mut id = 1;
        let node = chosen.into_node(&mut id);
        assert_eq!(node.label.as_deref(), Some("3-col"));
    }

    #[test]
    fn flow_row_items_wraps_and_emits_expand_indicator_chip() {
        let theme = ThemeTokens::dark();
        let config = FlowConfig {
            horizontal_spacing: 6.0,
            vertical_spacing: 8.0,
            max_items_per_line: Some(3),
            max_lines: Some(2),
            overflow: FlowOverflow::ExpandIndicator,
        };
        let tags: Vec<_> = (1..=8).map(|i| txt!("Tag {}", i)).collect();
        let view = flow_row_items(&theme, config, tags);

        let mut id = 1;
        let root = view.into_node(&mut id);
        assert_eq!(root.children.len(), 2, "should wrap into 2 rows");
        assert_eq!(root.children[0].children.len(), 3, "first row has 3 items");
        assert_eq!(
            root.children[1].children.len(),
            4,
            "second row has 3 items plus +2 more chip"
        );

        let mut labels = Vec::new();
        collect_labels(&root, &mut labels);
        assert!(labels.iter().any(|l| l == "+2 more"));
        assert!(!labels.iter().any(|l| l == "Tag 7"));

        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        let render_tags: Vec<_> = (1..=8).map(|i| txt!("Tag {}", i)).collect();
        app.mount_and_render(
            flow_row_items(&theme, config, render_tags),
            viewport(640.0, 320.0),
        );
        assert!(!app.display_list().commands.is_empty());
    }

    #[test]
    fn flow_row_items_clips_without_indicator_when_configured() {
        let theme = ThemeTokens::dark();
        let config = FlowConfig {
            horizontal_spacing: 6.0,
            vertical_spacing: 6.0,
            max_items_per_line: Some(2),
            max_lines: Some(2),
            overflow: FlowOverflow::Clip,
        };
        let items: Vec<_> = (1..=7).map(|i| txt!("Item {}", i)).collect();
        let view = flow_row_items(&theme, config, items);

        let mut id = 1;
        let root = view.into_node(&mut id);
        assert_eq!(root.children.len(), 2);
        assert_eq!(root.children[0].children.len(), 2);
        assert_eq!(root.children[1].children.len(), 2);

        let mut labels = Vec::new();
        collect_labels(&root, &mut labels);
        assert!(!labels.iter().any(|l| l.contains("more")));
    }

    #[test]
    fn flow_column_items_partitions_into_columns_with_overflow_chip() {
        let theme = ThemeTokens::dark();
        let config = FlowConfig {
            horizontal_spacing: 12.0,
            vertical_spacing: 4.0,
            max_items_per_line: Some(2),
            max_lines: Some(2),
            overflow: FlowOverflow::ExpandIndicator,
        };
        let items: Vec<_> = (1..=5).map(|i| txt!("ColItem {}", i)).collect();
        let view = flow_column_items(&theme, config, items);

        let mut id = 1;
        let root = view.into_node(&mut id);
        assert_eq!(root.children.len(), 2, "should partition into 2 columns");
        assert_eq!(root.children[0].children.len(), 2);
        assert_eq!(root.children[1].children.len(), 3);

        let mut labels = Vec::new();
        collect_labels(&root, &mut labels);
        assert!(labels.iter().any(|l| l == "+1 more"));

        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        let render_items: Vec<_> = (1..=5).map(|i| txt!("ColItem {}", i)).collect();
        app.mount_and_render(
            flow_column_items(&theme, config, render_items),
            viewport(640.0, 320.0),
        );
        assert!(!app.display_list().commands.is_empty());
    }

    #[test]
    fn resolve_sticky_header_handles_empty_before_first_and_last_section() {
        let empty = resolve_sticky_header(50.0, &[], 40.0);
        assert_eq!(
            empty,
            StickyHeaderState {
                active_index: None,
                push_offset_y: 0.0,
            }
        );

        let offsets = [100.0, 300.0, 520.0];
        let before = resolve_sticky_header(40.0, &offsets, 40.0);
        assert_eq!(before.active_index, None);
        assert_eq!(before.push_offset_y, 0.0);

        let last = resolve_sticky_header(600.0, &offsets, 40.0);
        assert_eq!(last.active_index, Some(2));
        assert_eq!(last.push_offset_y, 0.0);
    }

    #[test]
    fn resolve_sticky_header_pins_and_pushes_smoothly_on_next_section() {
        let offsets = [0.0, 200.0, 450.0];
        let header_height = 40.0;

        let pinned = resolve_sticky_header(120.0, &offsets, header_height);
        assert_eq!(pinned.active_index, Some(0));
        assert_eq!(pinned.push_offset_y, 0.0);

        let contact = resolve_sticky_header(160.0, &offsets, header_height);
        assert_eq!(contact.active_index, Some(0));
        assert_eq!(contact.push_offset_y, 0.0);

        let halfway = resolve_sticky_header(180.0, &offsets, header_height);
        assert_eq!(halfway.active_index, Some(0));
        assert!((halfway.push_offset_y - (-20.0)).abs() < 1e-4);

        let nearly_gone = resolve_sticky_header(195.0, &offsets, header_height);
        assert_eq!(nearly_gone.active_index, Some(0));
        assert!((nearly_gone.push_offset_y - (-35.0)).abs() < 1e-4);

        let handed_off = resolve_sticky_header(200.0, &offsets, header_height);
        assert_eq!(handed_off.active_index, Some(1));
        assert_eq!(handed_off.push_offset_y, 0.0);
    }

    #[test]
    fn sticky_header_section_mounts_and_renders_pinned_and_pushed() {
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(
            col![12.0;
                sticky_header_section(&theme, "Pinned Section", 0.0, txt!("Row A")),
                sticky_header_section(&theme, "Pushed Section", -18.0, txt!("Row B")),
            ],
            viewport(640.0, 360.0),
        );
        assert!(!app.display_list().commands.is_empty());
    }

    #[test]
    fn compute_baseline_offsets_and_baseline_aligned_row_align_mixed_sizes() {
        assert!(compute_baseline_offsets(&[], BaselineAlignMode::FirstBaseline).is_empty());
        assert_eq!(
            compute_baseline_offsets(&[16.0, 16.0], BaselineAlignMode::FirstBaseline),
            vec![0.0, 0.0]
        );

        let sizes = [32.0, 16.0, 12.0];
        let first = compute_baseline_offsets(&sizes, BaselineAlignMode::FirstBaseline);
        assert_eq!(first.len(), 3);
        assert!((first[0] - 0.0).abs() < 1e-4);
        assert!((first[1] - 12.8).abs() < 1e-4);
        assert!((first[2] - 16.0).abs() < 1e-4);

        let last = compute_baseline_offsets(&sizes, BaselineAlignMode::LastBaseline);
        assert!((last[0] - 0.0).abs() < 1e-4);
        assert!((last[1] - 16.0).abs() < 1e-4);
        assert!((last[2] - 20.0).abs() < 1e-4);

        let row_view = baseline_aligned_row(
            8.0,
            &[(32.0, "99"), (16.0, "ms"), (12.0, "p95")],
            BaselineAlignMode::FirstBaseline,
        );
        let mut id = 1;
        let root = row_view.into_node(&mut id);
        assert_eq!(root.children.len(), 3);
        assert_eq!(root.children[0].modifiers.padding_edges, Some([0.0, 0.0, 0.0, 0.0]));
        assert_eq!(
            root.children[1].modifiers.padding_edges,
            Some([12.8, 0.0, 0.0, 0.0])
        );
        assert_eq!(
            root.children[2].modifiers.padding_edges,
            Some([16.0, 0.0, 0.0, 0.0])
        );

        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme, StyleSheet::default());
        app.mount_and_render(
            baseline_aligned_row(
                8.0,
                &[(32.0, "99"), (16.0, "ms"), (12.0, "p95")],
                BaselineAlignMode::LastBaseline,
            ),
            viewport(480.0, 120.0),
        );
        assert!(!app.display_list().commands.is_empty());
    }
}
