//! Virtualized multi-column data table model inspired by `egui_extras::table`.
//!
//! Supports resizable columns with min/max clamping, tri-state column sorting,
//! single/multi row selection, and `O(1)` visible row windowing via [`VirtualListModel`].

use crate::rich_controls::SortDirection;
use crate::shared_string::SharedString;
use crate::virtual_list::{VirtualListModel, VirtualRange};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Column definition with resizable logical width bounds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VirtualTableColumn {
    pub id: SharedString,
    pub title: SharedString,
    pub width: f32,
    pub min_width: f32,
    pub max_width: f32,
    pub sortable: bool,
}

impl VirtualTableColumn {
    #[must_use]
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>, width: f32) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            width: width.max(24.0),
            min_width: 40.0,
            max_width: 1200.0,
            sortable: true,
        }
    }

    /// Resizes this column clamped within `[min_width, max_width]`.
    pub fn resize(&mut self, new_width: f32) {
        self.width = new_width.clamp(self.min_width, self.max_width);
    }
}

/// State model for a virtualized multi-column table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableModel {
    pub columns: Vec<VirtualTableColumn>,
    pub row_count: usize,
    pub row_height: u32,
    pub overscan: usize,
    pub sort: Option<(usize, SortDirection)>,
    pub selected_rows: BTreeSet<usize>,
}

impl TableModel {
    #[must_use]
    pub fn new(columns: Vec<VirtualTableColumn>, row_count: usize, row_height: u32) -> Self {
        Self {
            columns,
            row_count,
            row_height: row_height.max(1),
            overscan: 3,
            sort: None,
            selected_rows: BTreeSet::new(),
        }
    }

    /// Computes total horizontal width across all columns.
    #[must_use]
    pub fn total_width(&self) -> f32 {
        self.columns.iter().map(|c| c.width).sum()
    }

    /// Resizes column `index` clamped to its min/max bounds.
    pub fn resize_column(&mut self, index: usize, width: f32) {
        if let Some(col) = self.columns.get_mut(index) {
            col.resize(width);
        }
    }

    /// Cycles sort state on a sortable column: `None -> Asc -> Desc -> None`.
    pub fn toggle_sort(&mut self, index: usize) {
        let Some(col) = self.columns.get(index) else {
            return;
        };
        if !col.sortable {
            return;
        }
        self.sort = match self.sort {
            Some((cur, SortDirection::Ascending)) if cur == index => {
                Some((index, SortDirection::Descending))
            }
            Some((cur, SortDirection::Descending)) if cur == index => None,
            _ => Some((index, SortDirection::Ascending)),
        };
    }

    /// Selects a single row (clearing previous selection unless `extend` is `true`).
    pub fn select_row(&mut self, row: usize, extend: bool) {
        if row >= self.row_count {
            return;
        }
        if !extend {
            self.selected_rows.clear();
        }
        self.selected_rows.insert(row);
    }

    /// Computes the `O(1)` virtualized visible row slice for the given scroll offset and viewport height.
    #[must_use]
    pub fn visible_rows(&self, scroll_y: u32, viewport_h: u32) -> VirtualRange {
        VirtualListModel::new(self.row_count, self.row_height, self.overscan)
            .visible_range(scroll_y, viewport_h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_model_resizes_sorts_selects_and_virtualizes_rows() {
        let cols = vec![
            VirtualTableColumn::new("name", "Name", 180.0),
            VirtualTableColumn::new("size", "Size", 96.0),
        ];
        let mut table = TableModel::new(cols, 50_000, 28);
        assert!((table.total_width() - 276.0).abs() < 1e-5);

        table.resize_column(0, 10.0); // clamped to min_width 40.0
        assert!((table.columns[0].width - 40.0).abs() < 1e-5);

        table.toggle_sort(1);
        assert_eq!(table.sort, Some((1, SortDirection::Ascending)));
        table.toggle_sort(1);
        assert_eq!(table.sort, Some((1, SortDirection::Descending)));
        table.toggle_sort(1);
        assert_eq!(table.sort, None);

        table.select_row(12, false);
        table.select_row(15, true);
        assert_eq!(table.selected_rows.len(), 2);
        table.select_row(99_999, true); // out of range ignored
        assert_eq!(table.selected_rows.len(), 2);

        let range = table.visible_rows(2800, 560);
        assert!(range.end - range.start < 30);
    }
}
