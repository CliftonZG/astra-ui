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

const fn default_stick_threshold() -> f32 {
    4.0
}

/// Retained scroll, anchor, pinned-key, stick-to-bottom, and keyboard-focus state for a
/// virtualized list.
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
    /// When `true`, tail-anchors to the bottom whenever the viewport is already at the bottom.
    #[serde(default)]
    pub stick_to_bottom: bool,
    #[serde(default)]
    auto_follow_engaged: bool,
    #[serde(default = "default_stick_threshold")]
    stick_threshold: f32,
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
            stick_to_bottom: false,
            auto_follow_engaged: false,
            stick_threshold: default_stick_threshold(),
            offset_dirty: false,
        }
    }

    /// Enables or disables tail-anchored auto-follow mode on construction.
    #[must_use]
    pub fn with_stick_to_bottom(mut self, enabled: bool) -> Self {
        self.set_stick_to_bottom(enabled);
        self
    }

    /// Toggles tail-anchored auto-follow mode. Calling with the same value is a no-op so
    /// per-frame declarative builders do not re-engage auto-follow after a user scrolls up.
    pub fn set_stick_to_bottom(&mut self, enabled: bool) {
        if self.stick_to_bottom == enabled {
            return;
        }
        self.stick_to_bottom = enabled;
        self.auto_follow_engaged = enabled;
    }

    /// Returns `true` when stick-to-bottom is enabled and currently locked to the tail.
    #[must_use]
    pub const fn is_following_bottom(&self) -> bool {
        self.stick_to_bottom && self.auto_follow_engaged
    }

    /// Jumps to `max_scroll` and re-engages auto-follow when `stick_to_bottom` is enabled.
    pub fn jump_to_bottom(&mut self, max_scroll: f32) -> f32 {
        let target = if max_scroll.is_finite() {
            max_scroll.max(0.0)
        } else {
            0.0
        };
        if (self.offset - target).abs() > f32::EPSILON {
            self.offset = target;
            self.anchor = None;
            self.offset_dirty = true;
        }
        if self.stick_to_bottom {
            self.auto_follow_engaged = true;
        }
        target
    }

    /// Jumps to the bottom for fixed-extent `metrics` and re-engages auto-follow.
    pub fn scroll_to_bottom(&mut self, metrics: LazyMetrics) -> f32 {
        self.jump_to_bottom(metrics.max_scroll())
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
        if self.stick_to_bottom {
            self.auto_follow_engaged = false;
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
        if self.stick_to_bottom && clamped + self.stick_threshold < self.offset {
            self.auto_follow_engaged = false;
        }
        if (self.offset - clamped).abs() > f32::EPSILON {
            self.offset = clamped;
            self.anchor = None;
        }
        self.offset_dirty = false;
    }

    /// Syncs a live host scroll offset together with the current `max_scroll` bound so
    /// scrolling up disengages auto-follow and scrolling back to the bottom re-engages it.
    pub fn sync_external_offset_with_bounds(&mut self, offset: f32, max_scroll: f32) {
        let max_s = if max_scroll.is_finite() {
            max_scroll.max(0.0)
        } else {
            0.0
        };
        let clamped = if offset.is_finite() {
            offset.clamp(0.0, max_s)
        } else {
            0.0
        };
        if self.stick_to_bottom {
            self.auto_follow_engaged =
                max_s <= self.stick_threshold || clamped >= max_s - self.stick_threshold;
        }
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
        self.reconcile_anchor_with_max_scroll(
            metrics.total_items,
            metrics.max_scroll(),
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
        self.reconcile_anchor_impl(total_items, None, key_at, find_key, start_offset, index_at_offset)
    }

    /// Reconciles the anchor or snaps to `max_scroll` when tail-anchored auto-follow is active.
    pub fn reconcile_anchor_with_max_scroll(
        &mut self,
        total_items: usize,
        max_scroll: f32,
        key_at: impl Fn(usize) -> String,
        find_key: impl Fn(&str) -> Option<usize>,
        start_offset: impl Fn(usize) -> f32,
        index_at_offset: impl Fn(f32) -> usize,
    ) -> bool {
        let bound = if max_scroll.is_finite() {
            max_scroll.max(0.0)
        } else {
            0.0
        };
        self.reconcile_anchor_impl(
            total_items,
            Some(bound),
            key_at,
            find_key,
            start_offset,
            index_at_offset,
        )
    }

    fn reconcile_anchor_impl(
        &mut self,
        total_items: usize,
        max_scroll: Option<f32>,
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
            if self.stick_to_bottom {
                self.auto_follow_engaged = true;
            }
            if changed {
                self.offset_dirty = true;
            }
            return changed;
        }

        let mut adjusted = false;
        if self.is_following_bottom() {
            if let Some(bound) = max_scroll {
                if (bound - self.offset).abs() > 0.01 {
                    self.offset = bound;
                    self.offset_dirty = true;
                    adjusted = true;
                }
            }
        } else if !self.offset_dirty {
            if let Some(anchor) = &self.anchor {
                if let Some(new_idx) = find_key(&anchor.key).filter(|&i| i < total_items) {
                    let target = start_offset(new_idx) + anchor.intra_offset;
                    let target = max_scroll.map_or(target, |bound| target.clamp(0.0, bound));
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

}

mod navigation;

#[cfg(test)]
mod tests;
