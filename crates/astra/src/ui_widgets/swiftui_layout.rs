#![forbid(unsafe_code)]
//! Opt-in SwiftUI-inspired adaptive layout and measurement primitives:
//! - [`FitCandidate`], [`select_fitting_index`], and [`view_that_fits`] (SwiftUI `ViewThatFits`).
//! - [`PreferenceKey`] and [`PreferenceCollector`] for typed child-to-parent preference reduction.
//! - [`SafeAreaEdges`], [`safe_area_inset`], and [`ignores_safe_area`] for safe-area layout control.
//! - [`CustomLayout`] trait with built-in [`RadialLayout`] and [`MasonryLayout`] implementations.
//! - [`container_relative_frame`] for proportional container-relative sizing.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::marker::PhantomData;

use crate::prelude::*;
use astra_render::Rect;
use astra_style_layout::Constraints;
use astra_widgets::{ViewId, ViewModifier, ViewNode};

// ---------------------------------------------------------------------------
// 1. ViewThatFits
// ---------------------------------------------------------------------------

/// A single layout candidate for [`view_that_fits_candidates`], pairing its minimum required
/// `(min_width, min_height)` with a lazy builder invoked only when selected.
pub struct FitCandidate<V> {
    /// Minimum width required for this candidate to fit in logical pixels.
    pub min_width: f32,
    /// Minimum height required for this candidate to fit in logical pixels.
    pub min_height: f32,
    /// Lazy builder invoked only if this candidate is chosen.
    pub build: Box<dyn FnOnce() -> V>,
}

impl<V> FitCandidate<V> {
    /// Creates a new [`FitCandidate`] with minimum `(min_width, min_height)` and lazy builder.
    #[must_use]
    pub fn new(min_width: f32, min_height: f32, build: impl FnOnce() -> V + 'static) -> Self {
        Self {
            min_width,
            min_height,
            build: Box::new(build),
        }
    }

    /// Returns `true` if this candidate's minimum dimensions fit within `available`.
    #[must_use]
    pub fn fits(&self, available: Constraints) -> bool {
        fits_within(available, self.min_width, self.min_height)
    }
}

fn fits_within(available: Constraints, min_width: f32, min_height: f32) -> bool {
    let avail_w = available.max_width.max(0.0);
    let avail_h = available.max_height.max(0.0);
    min_width.max(0.0) <= avail_w && min_height.max(0.0) <= avail_h
}

/// SwiftUI `ViewThatFits` selection rule: returns the index of the first `(min_width, min_height)`
/// pair in `sizes` that fits within `available`, falling back to the last candidate index when
/// none fit (or `0` when `sizes` is empty).
#[must_use]
pub fn select_fitting_index(available: Constraints, sizes: &[(f32, f32)]) -> usize {
    if sizes.is_empty() {
        return 0;
    }
    sizes
        .iter()
        .position(|&(w, h)| fits_within(available, w, h))
        .unwrap_or(sizes.len() - 1)
}

/// SwiftUI `ViewThatFits`: selects the first candidate whose `(min_width, min_height)` fits
/// inside `available` (falling back to the last candidate if none fit), invokes only that
/// candidate's builder, and returns its [`ViewNode`]. Returns `None` if `candidates` is empty.
#[must_use]
pub fn view_that_fits(
    available: Constraints,
    candidates: Vec<(f32, f32, Box<dyn FnOnce() -> ViewNode>)>,
) -> Option<ViewNode> {
    if candidates.is_empty() {
        return None;
    }
    let sizes: Vec<(f32, f32)> = candidates.iter().map(|&(w, h, _)| (w, h)).collect();
    let idx = select_fitting_index(available, &sizes);
    let (_, _, build) = candidates.into_iter().nth(idx)?;
    Some(build())
}

/// Generic [`FitCandidate`]-based variant of [`view_that_fits`].
#[must_use]
pub fn view_that_fits_candidates<V>(
    available: Constraints,
    candidates: Vec<FitCandidate<V>>,
) -> Option<V> {
    if candidates.is_empty() {
        return None;
    }
    let sizes: Vec<(f32, f32)> = candidates
        .iter()
        .map(|c| (c.min_width, c.min_height))
        .collect();
    let idx = select_fitting_index(available, &sizes);
    let chosen = candidates.into_iter().nth(idx)?;
    Some((chosen.build)())
}

// ---------------------------------------------------------------------------
// 2. PreferenceKey & PreferenceCollector
// ---------------------------------------------------------------------------

/// SwiftUI `PreferenceKey`: typed bottom-up (child -> parent) value aggregation contract.
pub trait PreferenceKey {
    /// Aggregated value type carried from descendants up to an ancestor collector.
    type Value: Clone;

    /// Initial identity value used when no descendant emits a preference.
    fn default_value() -> Self::Value;

    /// Combines a newly emitted descendant value `next` into the accumulated `value`.
    fn reduce(value: &mut Self::Value, next: Self::Value);
}

thread_local! {
    /// Per-thread stacks of active [`PreferenceCollector`] accumulators keyed by `TypeId::of::<K>()`.
    static PREFERENCE_STACKS: RefCell<HashMap<TypeId, Vec<Box<dyn Any>>>> =
        RefCell::new(HashMap::new());
}

/// Panic-safe RAII guard ensuring an active preference frame is always popped on unwind.
struct PreferencePopGuard {
    key_type: TypeId,
    armed: bool,
}

impl PreferencePopGuard {
    fn new(key_type: TypeId) -> Self {
        Self {
            key_type,
            armed: true,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for PreferencePopGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let _ = PREFERENCE_STACKS.try_with(|stacks| {
            let mut map = stacks.borrow_mut();
            if let Some(stack) = map.get_mut(&self.key_type) {
                stack.pop();
                if stack.is_empty() {
                    map.remove(&self.key_type);
                }
            }
        });
    }
}

/// Accumulator and thread-local scope driver for a [`PreferenceKey`].
#[derive(Debug, Clone)]
pub struct PreferenceCollector<K: PreferenceKey> {
    value: K::Value,
    _marker: PhantomData<K>,
}

impl<K: PreferenceKey> Default for PreferenceCollector<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: PreferenceKey> PreferenceCollector<K> {
    /// Creates a new collector initialized with [`PreferenceKey::default_value`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            value: K::default_value(),
            _marker: PhantomData,
        }
    }

    /// Reduces `next` into this collector's accumulated value via [`PreferenceKey::reduce`].
    pub fn emit(&mut self, next: K::Value) {
        K::reduce(&mut self.value, next);
    }

    /// Returns a clone of the currently accumulated preference value.
    #[must_use]
    pub fn value(&self) -> K::Value {
        self.value.clone()
    }

    /// Emits `next` into the innermost active thread-local [`Self::with_collector`] scope for `K`.
    /// Returns `true` if a collector scope was active on the current thread, or `false` otherwise.
    pub fn emit_current(next: K::Value) -> bool
    where
        K: 'static,
        K::Value: 'static,
    {
        let key_type = TypeId::of::<K>();
        PREFERENCE_STACKS.with(|stacks| {
            let mut map = stacks.borrow_mut();
            if let Some(slot) = map.get_mut(&key_type).and_then(|stack| stack.last_mut()) {
                if let Some(acc) = slot.downcast_mut::<K::Value>() {
                    K::reduce(acc, next);
                    return true;
                }
            }
            false
        })
    }

    /// Runs `f` inside a panic-safe thread-local preference collection scope for `K`, returning
    /// `(output, collected_value)` reduced from all [`Self::emit_current`] calls made within `f`.
    pub fn with_collector<R>(f: impl FnOnce() -> R) -> (R, K::Value)
    where
        K: 'static,
        K::Value: 'static,
    {
        let key_type = TypeId::of::<K>();
        PREFERENCE_STACKS.with(|stacks| {
            stacks
                .borrow_mut()
                .entry(key_type)
                .or_default()
                .push(Box::new(K::default_value()));
        });
        let mut guard = PreferencePopGuard::new(key_type);
        let result = f();
        let collected = PREFERENCE_STACKS.with(|stacks| {
            let mut map = stacks.borrow_mut();
            let popped = map.get_mut(&key_type).and_then(Vec::pop);
            if map.get(&key_type).is_some_and(Vec::is_empty) {
                map.remove(&key_type);
            }
            popped
                .and_then(|boxed| boxed.downcast::<K::Value>().ok())
                .map_or_else(K::default_value, |b| *b)
        });
        guard.disarm();
        (result, collected)
    }
}

// ---------------------------------------------------------------------------
// 3. SafeAreaEdges, safe_area_inset & ignores_safe_area
// ---------------------------------------------------------------------------

/// Edge bitset mirroring SwiftUI's `Edge.Set` for safe-area layout modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SafeAreaEdges {
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
    pub left: bool,
}

impl SafeAreaEdges {
    /// Selects all four edges (`top`, `right`, `bottom`, `left`).
    #[must_use]
    pub const fn all() -> Self {
        Self {
            top: true,
            right: true,
            bottom: true,
            left: true,
        }
    }

    /// Selects vertical edges (`top` and `bottom`).
    #[must_use]
    pub const fn vertical() -> Self {
        Self {
            top: true,
            right: false,
            bottom: true,
            left: false,
        }
    }

    /// Selects horizontal edges (`left` and `right`).
    #[must_use]
    pub const fn horizontal() -> Self {
        Self {
            top: false,
            right: true,
            bottom: false,
            left: true,
        }
    }

    /// Returns `[top, right, bottom, left]` keeping only insets for enabled edges (clamped `>= 0`).
    #[must_use]
    pub fn apply_insets(self, insets: [f32; 4]) -> [f32; 4] {
        [
            if self.top { insets[0].max(0.0) } else { 0.0 },
            if self.right { insets[1].max(0.0) } else { 0.0 },
            if self.bottom { insets[2].max(0.0) } else { 0.0 },
            if self.left { insets[3].max(0.0) } else { 0.0 },
        ]
    }
}

/// SwiftUI `.safeAreaInset`: pairs `inset_bar` alongside `content` on the selected safe-area
/// `edges` and applies `[top, right, bottom, left]` safe-area `insets` to the active edges.
#[must_use]
pub fn safe_area_inset(
    insets: [f32; 4],
    edges: SafeAreaEdges,
    inset_bar: impl View + 'static,
    content: impl View + 'static,
) -> impl View {
    let [top, right, bottom, left] = edges.apply_insets(insets);

    let arranged = if edges.bottom && !edges.top {
        Container::new(vstack(0.0).push(content.flex_grow(1.0)).push(inset_bar))
    } else if edges.right && !edges.left && !edges.top && !edges.bottom {
        Container::new(hstack(0.0).push(content.flex_grow(1.0)).push(inset_bar))
    } else if edges.left && !edges.right && !edges.top && !edges.bottom {
        Container::new(hstack(0.0).push(inset_bar).push(content.flex_grow(1.0)))
    } else {
        Container::new(vstack(0.0).push(inset_bar).push(content.flex_grow(1.0)))
    };

    arranged.pad_edges(top, right, bottom, left)
}

/// SwiftUI `.ignoresSafeArea`: suppresses safe-area padding on `edges` while preserving safe-area
/// insets (`[top, right, bottom, left]`) on all non-ignored edges.
#[must_use]
pub fn ignores_safe_area(
    insets: [f32; 4],
    edges: SafeAreaEdges,
    content: impl View + 'static,
) -> impl View {
    let kept = SafeAreaEdges {
        top: !edges.top,
        right: !edges.right,
        bottom: !edges.bottom,
        left: !edges.left,
    };
    let [top, right, bottom, left] = kept.apply_insets(insets);
    container(content).pad_edges(top, right, bottom, left)
}

// ---------------------------------------------------------------------------
// 4. CustomLayout, RadialLayout & MasonryLayout
// ---------------------------------------------------------------------------

/// SwiftUI `Layout` protocol: two-pass custom measurement (`size_that_fits`) and
/// positioning (`place_subviews`) over subview intrinsic sizes.
pub trait CustomLayout {
    /// Computes the container's ideal `(width, height)` for `subview_sizes` within `proposal`.
    fn size_that_fits(&self, proposal: Constraints, subview_sizes: &[(f32, f32)]) -> (f32, f32);

    /// Computes top-left `(x, y)` coordinates within `bounds` for each subview in `subview_sizes`.
    fn place_subviews(&self, bounds: Rect, subview_sizes: &[(f32, f32)]) -> Vec<(f32, f32)>;
}

/// Built-in [`CustomLayout`] that arranges subviews evenly around a circle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialLayout {
    /// Explicit orbit radius in logical pixels; when `None`, derived automatically from bounds.
    pub radius: Option<f32>,
    /// Starting angle in radians (defaults to `-FRAC_PI_2`, i.e. 12 o'clock).
    pub start_angle_rad: f32,
}

impl Default for RadialLayout {
    fn default() -> Self {
        Self {
            radius: None,
            start_angle_rad: -FRAC_PI_2,
        }
    }
}

impl CustomLayout for RadialLayout {
    fn size_that_fits(&self, proposal: Constraints, subview_sizes: &[(f32, f32)]) -> (f32, f32) {
        if subview_sizes.is_empty() {
            return (0.0, 0.0);
        }
        let max_w = subview_sizes
            .iter()
            .fold(0.0_f32, |acc, &(w, _)| acc.max(w.max(0.0)));
        let max_h = subview_sizes
            .iter()
            .fold(0.0_f32, |acc, &(_, h)| acc.max(h.max(0.0)));
        let avail_w = proposal.max_width.max(0.0);
        let avail_h = proposal.max_height.max(0.0);

        if let Some(r) = self.radius {
            let r = r.max(0.0);
            let w = (2.0 * r + max_w).min(avail_w);
            let h = (2.0 * r + max_h).min(avail_h);
            (w, h)
        } else {
            let side = avail_w.min(avail_h);
            (side, side)
        }
    }

    fn place_subviews(&self, bounds: Rect, subview_sizes: &[(f32, f32)]) -> Vec<(f32, f32)> {
        let count = subview_sizes.len();
        if count == 0 {
            return Vec::new();
        }
        let cx = bounds.x + bounds.width * 0.5;
        let cy = bounds.y + bounds.height * 0.5;
        let max_half_w = subview_sizes
            .iter()
            .fold(0.0_f32, |acc, &(w, _)| acc.max(w.max(0.0) * 0.5));
        let max_half_h = subview_sizes
            .iter()
            .fold(0.0_f32, |acc, &(_, h)| acc.max(h.max(0.0) * 0.5));

        let radius = self.radius.map_or_else(
            || {
                (bounds.width * 0.5 - max_half_w)
                    .min(bounds.height * 0.5 - max_half_h)
                    .max(0.0)
            },
            |r| r.max(0.0),
        );

        let step = TAU / (count as f32);
        subview_sizes
            .iter()
            .enumerate()
            .map(|(i, &(w, h))| {
                let angle = self.start_angle_rad + (i as f32) * step;
                let item_cx = cx + radius * angle.cos();
                let item_cy = cy + radius * angle.sin();
                (item_cx - w.max(0.0) * 0.5, item_cy - h.max(0.0) * 0.5)
            })
            .collect()
    }
}

/// Built-in [`CustomLayout`] that packs variable-height subviews into the shortest column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasonryLayout {
    /// Number of vertical columns (clamped to at least `1`).
    pub columns: usize,
    /// Horizontal and vertical gap between tiles in logical pixels.
    pub spacing: f32,
}

impl Default for MasonryLayout {
    fn default() -> Self {
        Self {
            columns: 2,
            spacing: 8.0,
        }
    }
}

impl MasonryLayout {
    fn compute_layout(
        &self,
        origin_x: f32,
        origin_y: f32,
        avail_width: f32,
        subview_sizes: &[(f32, f32)],
    ) -> (Vec<(f32, f32)>, f32) {
        if subview_sizes.is_empty() {
            return (Vec::new(), 0.0);
        }
        let cols = self.columns.max(1);
        let gap = self.spacing.max(0.0);
        let col_w = ((avail_width.max(0.0) - gap * ((cols - 1) as f32)) / (cols as f32)).max(0.0);

        let mut col_heights = vec![0.0_f32; cols];
        let mut col_counts = vec![0_usize; cols];
        let mut positions = Vec::with_capacity(subview_sizes.len());

        for &(_, raw_h) in subview_sizes {
            let h = raw_h.max(0.0);
            let mut best_col = 0;
            let mut best_h = col_heights[0];
            for (c, &ch) in col_heights.iter().enumerate().skip(1) {
                if ch < best_h {
                    best_h = ch;
                    best_col = c;
                }
            }
            let y_offset = if col_counts[best_col] == 0 {
                0.0
            } else {
                col_heights[best_col] + gap
            };
            let x = origin_x + (best_col as f32) * (col_w + gap);
            let y = origin_y + y_offset;
            positions.push((x, y));

            col_heights[best_col] = y_offset + h;
            col_counts[best_col] += 1;
        }

        let total_height = col_heights.into_iter().fold(0.0_f32, f32::max);
        (positions, total_height)
    }
}

impl CustomLayout for MasonryLayout {
    fn size_that_fits(&self, proposal: Constraints, subview_sizes: &[(f32, f32)]) -> (f32, f32) {
        if subview_sizes.is_empty() {
            return (0.0, 0.0);
        }
        let avail_w = proposal.max_width.max(0.0);
        let (_, total_h) = self.compute_layout(0.0, 0.0, avail_w, subview_sizes);
        (avail_w, total_h)
    }

    fn place_subviews(&self, bounds: Rect, subview_sizes: &[(f32, f32)]) -> Vec<(f32, f32)> {
        let (positions, _) =
            self.compute_layout(bounds.x, bounds.y, bounds.width, subview_sizes);
        positions
    }
}

// ---------------------------------------------------------------------------
// 5. container_relative_frame
// ---------------------------------------------------------------------------

struct RelativeFrameView {
    child: ViewNode,
    width: Option<f32>,
    height: Option<f32>,
}

fn renumber_node(node: &mut ViewNode, next_id: &mut u64) {
    node.id = ViewId(*next_id);
    *next_id += 1;
    for child in &mut node.children {
        renumber_node(child, next_id);
    }
}

impl View for RelativeFrameView {
    fn into_node(mut self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        renumber_node(&mut self.child, next_id);
        ViewNode {
            id,
            kind: "Container".into(),
            label: None,
            spacing: 0.0,
            modifiers: ViewModifier {
                width: self.width,
                height: self.height,
                ..ViewModifier::default()
            },
            children: vec![self.child],
        }
    }
}

/// SwiftUI `.containerRelativeFrame`: sizes `child` to optional fractions of `container_size`
/// `(width, height)`. Negative dimensions or fractions are clamped to `0.0`.
#[must_use]
pub fn container_relative_frame(
    container_size: (f32, f32),
    width_fraction: Option<f32>,
    height_fraction: Option<f32>,
    child: impl View + 'static,
) -> impl View {
    let mut temp_id = 1;
    let child_node = child.into_node(&mut temp_id);
    let width = width_fraction.map(|f| container_size.0.max(0.0) * f.max(0.0));
    let height = height_fraction.map(|f| container_size.1.max(0.0) * f.max(0.0));
    RelativeFrameView {
        child: child_node,
        width,
        height,
    }
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn view_that_fits_selects_first_fitting_and_falls_back_to_last() {
        let sizes = [(400.0, 120.0), (240.0, 80.0), (100.0, 40.0)];

        assert_eq!(
            select_fitting_index(
                Constraints {
                    max_width: 500.0,
                    max_height: 200.0
                },
                &sizes
            ),
            0
        );
        assert_eq!(
            select_fitting_index(
                Constraints {
                    max_width: 300.0,
                    max_height: 100.0
                },
                &sizes
            ),
            1
        );
        // None fit -> falls back to last candidate.
        assert_eq!(
            select_fitting_index(
                Constraints {
                    max_width: 50.0,
                    max_height: 20.0
                },
                &sizes
            ),
            2
        );
        assert_eq!(
            select_fitting_index(
                Constraints {
                    max_width: 500.0,
                    max_height: 500.0
                },
                &[]
            ),
            0
        );
    }

    #[test]
    fn view_that_fits_invokes_only_selected_builder_and_handles_empty() {
        let empty = view_that_fits(
            Constraints {
                max_width: 300.0,
                max_height: 300.0,
            },
            Vec::new(),
        );
        assert!(empty.is_none());

        let called_wide = Rc::new(Cell::new(false));
        let called_compact = Rc::new(Cell::new(false));
        let cw = Rc::clone(&called_wide);
        let cc = Rc::clone(&called_compact);

        let chosen = view_that_fits(
            Constraints {
                max_width: 220.0,
                max_height: 100.0,
            },
            vec![
                (
                    400.0,
                    80.0,
                    Box::new(move || {
                        cw.set(true);
                        let mut id = 1;
                        text("wide").into_node(&mut id)
                    }),
                ),
                (
                    180.0,
                    60.0,
                    Box::new(move || {
                        cc.set(true);
                        let mut id = 1;
                        text("compact").into_node(&mut id)
                    }),
                ),
            ],
        )
        .expect("should select compact candidate");

        assert!(!called_wide.get());
        assert!(called_compact.get());
        assert_eq!(chosen.label.as_deref(), Some("compact"));

        // Also exercise FitCandidate<V> generic helper.
        let picked = view_that_fits_candidates(
            Constraints {
                max_width: 150.0,
                max_height: 100.0,
            },
            vec![
                FitCandidate::new(300.0, 50.0, || "large"),
                FitCandidate::new(120.0, 50.0, || "small"),
            ],
        );
        assert_eq!(picked, Some("small"));
    }

    struct MaxHeightKey;
    impl PreferenceKey for MaxHeightKey {
        type Value = f32;
        fn default_value() -> Self::Value {
            0.0
        }
        fn reduce(value: &mut Self::Value, next: Self::Value) {
            *value = value.max(next);
        }
    }

    #[test]
    fn preference_key_child_to_parent_reduction_and_nested_isolation() {
        // Direct collector usage.
        let mut direct = PreferenceCollector::<MaxHeightKey>::new();
        direct.emit(24.0);
        direct.emit(48.0);
        direct.emit(32.0);
        assert_eq!(direct.value(), 48.0);

        // Thread-local child -> parent propagation with nested scope isolation.
        assert!(!PreferenceCollector::<MaxHeightKey>::emit_current(99.0));
        let (inner_out, parent_max) = PreferenceCollector::<MaxHeightKey>::with_collector(|| {
            assert!(PreferenceCollector::<MaxHeightKey>::emit_current(30.0));
            let (_, child_max) = PreferenceCollector::<MaxHeightKey>::with_collector(|| {
                assert!(PreferenceCollector::<MaxHeightKey>::emit_current(120.0));
                assert!(PreferenceCollector::<MaxHeightKey>::emit_current(80.0));
            });
            assert_eq!(child_max, 120.0);
            assert!(PreferenceCollector::<MaxHeightKey>::emit_current(55.0));
            child_max
        });
        assert_eq!(inner_out, 120.0);
        assert_eq!(parent_max, 55.0);
        assert!(!PreferenceCollector::<MaxHeightKey>::emit_current(10.0));
    }

    #[test]
    fn preference_collector_cleans_up_on_panic() {
        let res = std::panic::catch_unwind(|| {
            let _ = PreferenceCollector::<MaxHeightKey>::with_collector(|| {
                PreferenceCollector::<MaxHeightKey>::emit_current(42.0);
                panic!("simulated child panic");
            });
        });
        assert!(res.is_err());
        assert!(!PreferenceCollector::<MaxHeightKey>::emit_current(7.0));
    }

    #[test]
    fn safe_area_inset_and_ignores_safe_area_apply_expected_padding() {
        let insets = [44.0, 12.0, 34.0, 12.0];

        let mut next_id = 1;
        let inset_node = safe_area_inset(
            insets,
            SafeAreaEdges::vertical(),
            text("tab bar"),
            text("body"),
        )
        .into_node(&mut next_id);
        assert_eq!(
            inset_node.modifiers.padding_edges,
            Some([44.0, 0.0, 34.0, 0.0])
        );

        let mut next_id = 1;
        let ignored_top = ignores_safe_area(
            insets,
            SafeAreaEdges {
                top: true,
                right: false,
                bottom: false,
                left: false,
            },
            text("hero"),
        )
        .into_node(&mut next_id);
        assert_eq!(
            ignored_top.modifiers.padding_edges,
            Some([0.0, 12.0, 34.0, 12.0])
        );

        let mut next_id = 1;
        let ignored_all =
            ignores_safe_area(insets, SafeAreaEdges::all(), text("edge-to-edge"))
                .into_node(&mut next_id);
        assert_eq!(
            ignored_all.modifiers.padding_edges,
            Some([0.0, 0.0, 0.0, 0.0])
        );
    }

    #[test]
    fn radial_layout_places_items_equidistant_from_center() {
        let layout = RadialLayout {
            radius: Some(100.0),
            start_angle_rad: 0.0,
        };
        let items = [(20.0, 20.0); 4];
        let size = layout.size_that_fits(
            Constraints {
                max_width: 400.0,
                max_height: 400.0,
            },
            &items,
        );
        assert_eq!(size, (220.0, 220.0));

        let bounds = Rect::new(0.0, 0.0, 300.0, 300.0);
        let positions = layout.place_subviews(bounds, &items);
        assert_eq!(positions.len(), 4);

        // Item 0 at angle 0 (3 o'clock): center (250, 150) -> top-left (240, 140)
        assert!((positions[0].0 - 240.0).abs() < 1e-3);
        assert!((positions[0].1 - 140.0).abs() < 1e-3);
        // Item 2 at angle PI (9 o'clock): center (50, 150) -> top-left (40, 140)
        assert!((positions[2].0 - 40.0).abs() < 1e-3);
        assert!((positions[2].1 - 140.0).abs() < 1e-3);
    }

    #[test]
    fn masonry_layout_packs_shortest_column_and_measures_height() {
        let layout = MasonryLayout {
            columns: 2,
            spacing: 10.0,
        };
        // Item heights: col0 gets 100, col1 gets 40, then col1 (40 < 100) gets 50 -> col1=100,
        // then col0 (tie -> col0) gets 30 -> col0=140.
        let items = [(100.0, 100.0), (100.0, 40.0), (100.0, 50.0), (100.0, 30.0)];
        let size = layout.size_that_fits(
            Constraints {
                max_width: 210.0,
                max_height: 1000.0,
            },
            &items,
        );
        assert_eq!(size, (210.0, 140.0));

        let bounds = Rect::new(10.0, 20.0, 210.0, 140.0);
        let pos = layout.place_subviews(bounds, &items);
        assert_eq!(
            pos,
            vec![
                (10.0, 20.0),   // col 0, y=0
                (120.0, 20.0),  // col 1, y=0
                (120.0, 70.0),  // col 1, y=40+10
                (10.0, 130.0),  // col 0, y=100+10
            ]
        );
    }

    #[test]
    fn container_relative_frame_sets_proportional_dimensions() {
        let mut next_id = 1;
        let node =
            container_relative_frame((800.0, 600.0), Some(0.5), Some(0.25), text("card"))
                .into_node(&mut next_id);
        assert_eq!(node.modifiers.width, Some(400.0));
        assert_eq!(node.modifiers.height, Some(150.0));

        let mut next_id = 1;
        let width_only =
            container_relative_frame((500.0, 400.0), Some(0.8), None, text("banner"))
                .into_node(&mut next_id);
        assert_eq!(width_only.modifiers.width, Some(400.0));
        assert_eq!(width_only.modifiers.height, None);
    }
}
