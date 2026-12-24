//! O(1) virtualized lists and sortable data-grid models for unbounded collections.

use serde::{Deserialize, Serialize};

/// Visible index window returned by [`VirtualListModel::visible_range`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualRange {
    pub start: usize,
    pub end: usize,
    pub offset_y: u32,
}

/// Computes the exact subset of items to mount for arbitrarily large lists.
#[derive(Debug, Clone, Copy)]
pub struct VirtualListModel {
    pub total_items: usize,
    pub row_height_px: u32,
    pub overscan: usize,
}

impl VirtualListModel {
    #[must_use]
    pub fn new(total_items: usize, row_height_px: u32, overscan: usize) -> Self {
        Self {
            total_items,
            row_height_px: row_height_px.max(1),
            overscan,
        }
    }

    /// Returns the visible index range `[start, end)` plus pixel offset in O(1) time.
    #[must_use]
    pub fn visible_range(&self, scroll_y_px: u32, viewport_height_px: u32) -> VirtualRange {
        if self.total_items == 0 {
            return VirtualRange {
                start: 0,
                end: 0,
                offset_y: 0,
            };
        }
        let first_visible = (scroll_y_px / self.row_height_px) as usize;
        let visible_count = (viewport_height_px / self.row_height_px) as usize + 1;
        let start = first_visible
            .saturating_sub(self.overscan)
            .min(self.total_items);
        let end = (first_visible + visible_count + self.overscan).min(self.total_items);
        VirtualRange {
            start,
            end,
            offset_y: (start as u32).saturating_mul(self.row_height_px),
        }
    }
}

/// Virtualized data grid with column definitions and row counts.
#[derive(Debug, Clone)]
pub struct DataGridModel {
    pub columns: Vec<String>,
    pub rows: VirtualListModel,
}

impl DataGridModel {
    #[must_use]
    pub fn new(columns: Vec<String>, total_rows: usize, row_height_px: u32) -> Self {
        Self {
            columns,
            rows: VirtualListModel::new(total_rows, row_height_px, 4),
        }
    }
}

/// Geometry parameters describing a fixed-size virtualized list along its scroll axis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LazyMetrics {
    pub total_items: usize,
    pub item_extent: f32,
    pub spacing: f32,
    pub viewport_extent: f32,
}

impl LazyMetrics {
    #[must_use]
    pub fn new(total_items: usize, item_extent: f32, spacing: f32, viewport_extent: f32) -> Self {
        Self {
            total_items,
            item_extent: item_extent.max(1.0),
            spacing: spacing.max(0.0),
            viewport_extent: viewport_extent.max(0.0),
        }
    }

    /// Distance from the start of one item to the start of the next (`item_extent + spacing`).
    #[must_use]
    pub fn stride(self) -> f32 {
        self.item_extent.max(1.0) + self.spacing.max(0.0)
    }

    /// Total scrollable extent occupied by all items and inter-item gaps.
    #[must_use]
    pub fn content_extent(self) -> f32 {
        if self.total_items == 0 {
            return 0.0;
        }
        self.total_items as f32 * self.item_extent.max(1.0)
            + self.total_items.saturating_sub(1) as f32 * self.spacing.max(0.0)
    }

    /// Maximum valid scroll offset along the primary axis.
    #[must_use]
    pub fn max_scroll(self) -> f32 {
        (self.content_extent() - self.viewport_extent.max(0.0)).max(0.0)
    }
}
