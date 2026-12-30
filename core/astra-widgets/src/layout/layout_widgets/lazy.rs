use super::*;

/// Stateful lazy list supporting sticky headers, scroll-to-index, and overscan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LazyListState {
    pub total_items: usize,
    pub item_height_px: u32,
    pub overscan: usize,
    pub scroll_offset_px: u32,
    pub viewport_height_px: u32,
    pub sticky_header_indices: Vec<usize>,
}

impl LazyListState {
    #[must_use]
    pub fn new(
        total_items: usize,
        item_height_px: u32,
        overscan: usize,
        viewport_height_px: u32,
    ) -> Self {
        Self {
            total_items,
            item_height_px: item_height_px.max(1),
            overscan,
            scroll_offset_px: 0,
            viewport_height_px,
            sticky_header_indices: Vec::new(),
        }
    }
    #[must_use]
    pub fn with_sticky_headers(mut self, mut indices: Vec<usize>) -> Self {
        indices.sort_unstable();
        indices.dedup();
        self.sticky_header_indices = indices;
        self
    }
    #[must_use]
    pub fn max_scroll_px(&self) -> u32 {
        let content_h = (self.total_items as u64).saturating_mul(self.item_height_px as u64);
        content_h
            .saturating_sub(self.viewport_height_px as u64)
            .min(u32::MAX as u64) as u32
    }
    pub fn scroll_by(&mut self, delta_px: i32) {
        self.scroll_offset_px = (self.scroll_offset_px as i64 + delta_px as i64)
            .clamp(0, self.max_scroll_px() as i64) as u32;
    }
    pub fn scroll_to_index(&mut self, index: usize) {
        if self.total_items == 0 {
            self.scroll_offset_px = 0;
            return;
        }
        let raw = (index.min(self.total_items - 1) as u64)
            .saturating_mul(self.item_height_px as u64)
            .min(u32::MAX as u64) as u32;
        self.scroll_offset_px = raw.min(self.max_scroll_px());
    }
    #[must_use]
    pub fn visible_range(&self) -> VirtualRange {
        if self.total_items == 0 {
            return VirtualRange {
                start: 0,
                end: 0,
                offset_y: 0,
            };
        }
        let first = (self.scroll_offset_px / self.item_height_px) as usize;
        let count = (self.viewport_height_px / self.item_height_px) as usize + 1;
        let start = first.saturating_sub(self.overscan).min(self.total_items);
        let end = (first + count + self.overscan).min(self.total_items);
        VirtualRange {
            start,
            end,
            offset_y: (start as u32).saturating_mul(self.item_height_px),
        }
    }
    /// Returns the sticky header index pinned at the top of the current viewport, if any.
    #[must_use]
    pub fn active_sticky_header(&self) -> Option<usize> {
        let first = (self.scroll_offset_px / self.item_height_px) as usize;
        self.sticky_header_indices
            .iter()
            .copied()
            .take_while(|&idx| idx <= first)
            .last()
    }
}

/// Stateful lazy grid supporting multi-column virtualization, sticky header rows, and scroll-to-index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LazyGridState {
    pub total_items: usize,
    pub columns: usize,
    pub row_height_px: u32,
    pub overscan: usize,
    pub scroll_offset_px: u32,
    pub viewport_height_px: u32,
    pub sticky_header_rows: Vec<usize>,
}

impl LazyGridState {
    #[must_use]
    pub fn new(
        total_items: usize,
        columns: usize,
        row_height_px: u32,
        overscan: usize,
        viewport_height_px: u32,
    ) -> Self {
        Self {
            total_items,
            columns: columns.max(1),
            row_height_px: row_height_px.max(1),
            overscan,
            scroll_offset_px: 0,
            viewport_height_px,
            sticky_header_rows: Vec::new(),
        }
    }
    #[must_use]
    pub fn with_sticky_header_rows(mut self, mut rows: Vec<usize>) -> Self {
        rows.sort_unstable();
        rows.dedup();
        self.sticky_header_rows = rows;
        self
    }
    #[must_use]
    pub fn row_count(&self) -> usize {
        self.total_items.div_ceil(self.columns)
    }
    #[must_use]
    pub fn max_scroll_px(&self) -> u32 {
        let content_h = (self.row_count() as u64).saturating_mul(self.row_height_px as u64);
        content_h
            .saturating_sub(self.viewport_height_px as u64)
            .min(u32::MAX as u64) as u32
    }
    pub fn scroll_by(&mut self, delta_px: i32) {
        self.scroll_offset_px = (self.scroll_offset_px as i64 + delta_px as i64)
            .clamp(0, self.max_scroll_px() as i64) as u32;
    }
    pub fn scroll_to_index(&mut self, item_index: usize) {
        if self.total_items == 0 {
            self.scroll_offset_px = 0;
            return;
        }
        let row = item_index.min(self.total_items - 1) / self.columns;
        let raw = (row as u64)
            .saturating_mul(self.row_height_px as u64)
            .min(u32::MAX as u64) as u32;
        self.scroll_offset_px = raw.min(self.max_scroll_px());
    }
    /// Returns the visible item range `[start, end)` and top row `offset_y`.
    #[must_use]
    pub fn visible_range(&self) -> VirtualRange {
        let rows = self.row_count();
        if rows == 0 {
            return VirtualRange {
                start: 0,
                end: 0,
                offset_y: 0,
            };
        }
        let first_row = (self.scroll_offset_px / self.row_height_px) as usize;
        let vis_rows = (self.viewport_height_px / self.row_height_px) as usize + 1;
        let start_row = first_row.saturating_sub(self.overscan).min(rows);
        let end_row = (first_row + vis_rows + self.overscan).min(rows);
        VirtualRange {
            start: (start_row * self.columns).min(self.total_items),
            end: (end_row * self.columns).min(self.total_items),
            offset_y: (start_row as u32).saturating_mul(self.row_height_px),
        }
    }
    #[must_use]
    pub fn active_sticky_header_row(&self) -> Option<usize> {
        let first_row = (self.scroll_offset_px / self.row_height_px) as usize;
        self.sticky_header_rows
            .iter()
            .copied()
            .take_while(|&row| row <= first_row)
            .last()
    }
}
