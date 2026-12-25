//! Programmatic scrolling and keyboard focus navigation for [`LazyListController`].

use super::LazyListController;
use crate::virtual_list::LazyMetrics;

impl LazyListController {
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
        if self.stick_to_bottom {
            self.auto_follow_engaged = target >= max_scroll - self.stick_threshold;
        }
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
        if self.stick_to_bottom {
            self.auto_follow_engaged = next >= max_scroll - self.stick_threshold;
        }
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
