#![forbid(unsafe_code)]
//! Opt-in SwiftUI-inspired adaptive layout and measurement primitives:
//! - [`FitCandidate`], [`select_fitting_index`], and [`view_that_fits`] (SwiftUI `ViewThatFits`).
//! - [`PreferenceKey`] and [`PreferenceCollector`] for typed child-to-parent preference reduction.
//! - [`SafeAreaEdges`], [`safe_area_inset`], and [`ignores_safe_area`] for safe-area layout control.
//! - [`CustomLayout`] trait with built-in [`RadialLayout`] and [`MasonryLayout`] implementations.
//! - [`container_relative_frame`] for proportional container-relative sizing.

mod custom_layout;
pub use custom_layout::*;

/// `(min_width, min_height, builder)` tuple used by [`view_that_fits`].
pub type ViewFitEntry = (f32, f32, Box<dyn FnOnce() -> ViewNode>);


use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;

use crate::prelude::*;
use astra_style_layout::Constraints;
use astra_widgets::ViewNode;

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
    candidates: Vec<ViewFitEntry>,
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
#[cfg(test)]
mod tests;
