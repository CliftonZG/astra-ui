//! Retained scroll controller, top-key scroll anchoring, pinned rows, and keyboard
//! navigation for virtualized lists.

use crate::virtual_list::LazyMetrics;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Leading visible item key and its pixel offset past the viewport's leading edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScrollAnchor {
    pub key: String,
    pub intra_offset: f32,
}

/// Bounded set of item indices selected for materialization in one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct LazyViewportPlan {
    pub visible_start: usize,
    pub visible_end: usize,
    pub materialized_indices: Vec<usize>,
    pub content_extent: f32,
    pub max_scroll: f32,
}

/// Retained scroll, anchor, pinned-key, and keyboard-focus state for a virtualized list.
///
/// Keep one controller alongside your application data (similar to Compose's
/// `LazyListState` or Flutter's `ScrollController`) so insertions above the viewport
/// preserve the visible top key and intra-row offset without building offscreen rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LazyListController {
    pub scroll_id: String,
    pub offset: f32,
    pub anchor: Option<ScrollAnchor>,
    pub focused_index: Option<usize>,
    pub focused_key: Option<String>,
    pub pinned_keys: Vec<String>,
    #[serde(skip)]
    offset_dirty: bool,
}

impl LazyListController {
    /// Creates a new controller bound to `scroll_id` starting at offset `0.0`.
    #[must_use]
    pub fn new(scroll_id: impl Into<String>) -> Self {
        Self {
            scroll_id: scroll_id.into(),
            offset: 0.0,
            anchor: None,
            focused_index: None,
            focused_key: None,
            pinned_keys: Vec::new(),
            offset_dirty: false,
        }
    }

    /// Returns the current logical scroll offset along the primary axis.
    #[must_use]
    pub const fn offset(&self) -> f32 {
        self.offset
    }

    /// Programmatically sets the scroll offset and marks it to push to the host on next render.
    pub fn set_offset(&mut self, offset: f32) {
        let clamped = if offset.is_finite() {
            offset.max(0.0)
        } else {
            0.0
        };
        if (self.offset - clamped).abs() > f32::EPSILON {
            self.offset = clamped;
            self.anchor = None;
            self.offset_dirty = true;
        }
    }

    /// Syncs a live scroll offset read back from the host (wheel/trackpad/scrollbar)
    /// without marking the controller as needing to overwrite host state.
    pub fn sync_external_offset(&mut self, offset: f32) {
        let clamped = if offset.is_finite() {
            offset.max(0.0)
        } else {
            0.0
        };
        if (self.offset - clamped).abs() > f32::EPSILON {
            self.offset = clamped;
            self.anchor = None;
        }
        self.offset_dirty = false;
    }

    /// Consumes and returns a programmatically updated offset to apply to the host.
    pub fn take_pending_offset(&mut self) -> Option<f32> {
        if self.offset_dirty {
            self.offset_dirty = false;
            Some(self.offset)
        } else {
            None
        }
    }

    /// Keeps `key` materialized even when scrolled outside the visible + overscan window.
    pub fn pin_key(&mut self, key: impl Into<String>) {
        let key = key.into();
        if !self.pinned_keys.iter().any(|existing| existing == &key) {
            self.pinned_keys.push(key);
        }
    }

    /// Releases a previously pinned key so it can be disposed when offscreen.
    pub fn unpin_key(&mut self, key: &str) {
        self.pinned_keys.retain(|existing| existing != key);
    }

    /// Replaces the full list of explicitly pinned keys.
    pub fn set_pinned_keys(&mut self, keys: Vec<String>) {
        self.pinned_keys = keys;
    }

    /// Reconciles the stored top-row [`ScrollAnchor`] against the current item order.
    ///
    /// When items are inserted or removed above the viewport, adjusts `self.offset` so the
    /// anchored key remains at the exact same `intra_offset` from the leading viewport edge.
    /// Returns `true` if `self.offset` changed.
    pub fn reconcile_anchor(
        &mut self,
        metrics: LazyMetrics,
        key_at: impl Fn(usize) -> String,
        find_key: impl Fn(&str) -> Option<usize>,
    ) -> bool {
        let stride = metrics.stride();
        self.reconcile_anchor_custom(
            metrics.total_items,
            key_at,
            find_key,
            |idx| idx as f32 * stride,
            |offset| (offset / stride).floor() as usize,
        )
    }

    /// Reconciles the stored top-row [`ScrollAnchor`] using custom item offset/index functions.
    pub fn reconcile_anchor_custom(
        &mut self,
        total_items: usize,
        key_at: impl Fn(usize) -> String,
        find_key: impl Fn(&str) -> Option<usize>,
        start_offset: impl Fn(usize) -> f32,
        index_at_offset: impl Fn(f32) -> usize,
    ) -> bool {
        if total_items == 0 {
            let changed = self.offset != 0.0;
            self.offset = 0.0;
            self.anchor = None;
            self.focused_index = None;
            if changed {
                self.offset_dirty = true;
            }
            return changed;
        }

        let mut adjusted = false;
        if !self.offset_dirty {
            if let Some(anchor) = &self.anchor {
                if let Some(new_idx) = find_key(&anchor.key).filter(|&i| i < total_items) {
                    let target = start_offset(new_idx) + anchor.intra_offset;
                    if (target - self.offset).abs() > 0.01 {
                        self.offset = target;
                        self.offset_dirty = true;
                        adjusted = true;
                    }
                }
            }
        }

        if let Some(ref fkey) = self.focused_key {
            self.focused_index = find_key(fkey).filter(|&i| i < total_items);
        } else if let Some(idx) = self.focused_index {
            if idx >= total_items {
                self.focused_index = Some(total_items - 1);
            }
        }

        let top_idx = index_at_offset(self.offset.max(0.0)).min(total_items - 1);
        let intra_offset = (self.offset - start_offset(top_idx)).max(0.0);
        self.anchor = Some(ScrollAnchor {
            key: key_at(top_idx),
            intra_offset,
        });
        adjusted
    }

    /// Computes the exact bounded set of indices to build for the current viewport:
    /// `[visible_start..visible_end)` union resolved `pinned_keys` union `focused_index`.
    #[must_use]
    pub fn plan(
        &self,
        metrics: LazyMetrics,
        overscan: usize,
        find_key: impl Fn(&str) -> Option<usize>,
    ) -> LazyViewportPlan {
        let stride = metrics.stride();
        let content_extent = metrics.content_extent();
        let max_scroll = metrics.max_scroll();
        if metrics.total_items == 0 {
            return LazyViewportPlan {
                visible_start: 0,
                visible_end: 0,
                materialized_indices: Vec::new(),
                content_extent: 0.0,
                max_scroll: 0.0,
            };
        }
        let offset = self.offset.clamp(0.0, max_scroll);
        let first_visible = (offset / stride).floor() as usize;
        let visible_count = (metrics.viewport_extent.max(0.0) / stride).ceil() as usize + 1;
        let visible_start = first_visible
            .saturating_sub(overscan)
            .min(metrics.total_items);
        let visible_end = first_visible
            .saturating_add(visible_count)
            .saturating_add(overscan)
            .min(metrics.total_items);

        let mut indices = BTreeSet::new();
        for idx in visible_start..visible_end {
            indices.insert(idx);
        }
        for key in &self.pinned_keys {
            if let Some(idx) = find_key(key).filter(|&i| i < metrics.total_items) {
                indices.insert(idx);
            }
        }
        if let Some(idx) = self.focused_index.filter(|&i| i < metrics.total_items) {
            indices.insert(idx);
        }

        LazyViewportPlan {
            visible_start,
            visible_end,
            materialized_indices: indices.into_iter().collect(),
            content_extent,
            max_scroll,
        }
    }

    /// Scrolls so `index` is aligned at the leading edge of the viewport (clamped).
    pub fn scroll_to_index(&mut self, index: usize, metrics: LazyMetrics) -> f32 {
        if metrics.total_items == 0 {
            self.set_offset(0.0);
            return 0.0;
        }
        let stride = metrics.stride();
        let max_scroll = metrics.max_scroll();
        let target = (index.min(metrics.total_items - 1) as f32 * stride).clamp(0.0, max_scroll);
        self.offset = target;
        self.anchor = None;
        self.offset_dirty = true;
        target
    }

    /// Scrolls to the item matching `key`, returning its resolved index if found.
    pub fn scroll_to_key(
        &mut self,
        key: &str,
        metrics: LazyMetrics,
        find_key: impl Fn(&str) -> Option<usize>,
    ) -> Option<usize> {
        let idx = find_key(key).filter(|&i| i < metrics.total_items)?;
        self.scroll_to_index(idx, metrics);
        Some(idx)
    }

    /// Minimal scroll to bring `index` fully inside the viewport. Returns `true` if offset moved.
    pub fn ensure_visible(&mut self, index: usize, metrics: LazyMetrics) -> bool {
        if metrics.total_items == 0 {
            return false;
        }
        let idx = index.min(metrics.total_items - 1);
        let extent = metrics.item_extent.max(1.0);
        let stride = metrics.stride();
        let max_scroll = metrics.max_scroll();
        let item_start = idx as f32 * stride;
        let item_end = item_start + extent;
        let next = if item_start < self.offset {
            item_start
        } else if item_end > self.offset + metrics.viewport_extent {
            (item_end - metrics.viewport_extent).max(0.0)
        } else {
            return false;
        }
        .clamp(0.0, max_scroll);
        if (next - self.offset).abs() <= f32::EPSILON {
            return false;
        }
        self.offset = next;
        self.anchor = None;
        self.offset_dirty = true;
        true
    }

    /// Focuses `index` (clamped) and scrolls minimally so it is visible and materialized.
    pub fn focus_index(
        &mut self,
        index: usize,
        metrics: LazyMetrics,
        key_at: impl Fn(usize) -> String,
    ) -> Option<usize> {
        if metrics.total_items == 0 {
            self.focused_index = None;
            self.focused_key = None;
            return None;
        }
        let target = index.min(metrics.total_items - 1);
        self.focused_index = Some(target);
        self.focused_key = Some(key_at(target));
        self.ensure_visible(target, metrics);
        Some(target)
    }

    /// Moves keyboard/accessibility focus by `delta` items and scrolls to keep it visible.
    pub fn move_focus(
        &mut self,
        delta: isize,
        metrics: LazyMetrics,
        key_at: impl Fn(usize) -> String,
    ) -> Option<usize> {
        if metrics.total_items == 0 {
            self.focused_index = None;
            self.focused_key = None;
            return None;
        }
        let current = self.focused_index.unwrap_or(0) as isize;
        let target = (current + delta).clamp(0, (metrics.total_items - 1) as isize) as usize;
        self.focus_index(target, metrics, key_at)
    }

    /// Handles standard list navigation keys (`ArrowUp`/`ArrowDown` or `ArrowLeft`/`ArrowRight`,
    /// `PageUp`/`PageDown`, `Home`/`End`) and scrolls offscreen items into view.
    pub fn handle_key(
        &mut self,
        key: &str,
        horizontal: bool,
        is_rtl: bool,
        metrics: LazyMetrics,
        key_at: impl Fn(usize) -> String,
    ) -> Option<usize> {
        if metrics.total_items == 0 {
            return None;
        }
        let page = ((metrics.viewport_extent / metrics.stride()).floor() as isize).max(1);
        match key {
            "Home" => self.focus_index(0, metrics, key_at),
            "End" => self.focus_index(metrics.total_items - 1, metrics, key_at),
            "PageDown" => self.move_focus(page, metrics, key_at),
            "PageUp" => self.move_focus(-page, metrics, key_at),
            "ArrowDown" if !horizontal => self.move_focus(1, metrics, key_at),
            "ArrowUp" if !horizontal => self.move_focus(-1, metrics, key_at),
            "ArrowRight" if horizontal => {
                self.move_focus(if is_rtl { -1 } else { 1 }, metrics, key_at)
            }
            "ArrowLeft" if horizontal => {
                self.move_focus(if is_rtl { 1 } else { -1 }, metrics, key_at)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_anchor_preserves_top_key_and_intra_offset_across_prepend() {
        let mut keys: Vec<String> = (0..100).map(|i| format!("row-{i}")).collect();
        let mut ctrl = LazyListController::new("items");
        let metrics = LazyMetrics::new(keys.len(), 32.0, 0.0, 240.0);
        ctrl.set_offset(330.0); // row-10 (320.0) + 10.0 px intra-row offset
        assert!(ctrl.take_pending_offset().is_some());
        ctrl.reconcile_anchor(
            metrics,
            |i| keys[i].clone(),
            |k| keys.iter().position(|x| x == k),
        );
        assert_eq!(
            ctrl.anchor,
            Some(ScrollAnchor {
                key: "row-10".into(),
                intra_offset: 10.0,
            })
        );

        let mut prepended: Vec<String> = (0..25).map(|i| format!("new-{i}")).collect();
        prepended.append(&mut keys);
        keys = prepended;

        let next_metrics = LazyMetrics::new(keys.len(), 32.0, 0.0, 240.0);
        let adjusted = ctrl.reconcile_anchor(
            next_metrics,
            |i| keys[i].clone(),
            |k| keys.iter().position(|x| x == k),
        );
        assert!(adjusted);
        assert!((ctrl.offset() - (35.0 * 32.0 + 10.0)).abs() < 0.01);
        assert_eq!(
            ctrl.anchor,
            Some(ScrollAnchor {
                key: "row-10".into(),
                intra_offset: 10.0,
            })
        );
    }

    #[test]
    fn plan_bounds_materialization_with_pinned_and_focused_rows() {
        let mut ctrl = LazyListController::new("huge");
        let metrics = LazyMetrics::new(100_000, 32.0, 0.0, 256.0);
        ctrl.set_offset(50_000.0 * 32.0);
        ctrl.pin_key("row-5");
        ctrl.focused_index = Some(99_999);
        let plan = ctrl.plan(metrics, 2, |k| k.strip_prefix("row-")?.parse().ok());
        assert!(plan.materialized_indices.contains(&5));
        assert!(plan.materialized_indices.contains(&50_000));
        assert!(plan.materialized_indices.contains(&99_999));
        assert!(plan.materialized_indices.len() <= 16);
    }
}
