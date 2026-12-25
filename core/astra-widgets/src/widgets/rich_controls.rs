//! Rich interactive state models: date picker, color picker (HSV/RGB/Hex), sortable table, and drag/drop.

use crate::virtual_list::VirtualRange;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Calendar date value `(year, month, day)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl CalendarDate {
    #[must_use]
    pub const fn new(year: i32, month: u8, day: u8) -> Self {
        Self { year, month, day }
    }

    #[must_use]
    pub const fn is_leap_year(year: i32) -> bool {
        (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
    }

    #[must_use]
    pub const fn days_in_month(year: i32, month: u8) -> u8 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if Self::is_leap_year(year) => 29,
            2 => 28,
            _ => 0,
        }
    }

    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.month >= 1
            && self.month <= 12
            && self.day >= 1
            && self.day <= Self::days_in_month(self.year, self.month)
    }
}

/// Interactive calendar date picker state with min/max bounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatePickerState {
    pub visible_year: i32,
    pub visible_month: u8,
    pub selected: Option<CalendarDate>,
    pub min_date: Option<CalendarDate>,
    pub max_date: Option<CalendarDate>,
}

impl DatePickerState {
    #[must_use]
    pub fn new(year: i32, month: u8) -> Self {
        Self {
            visible_year: year,
            visible_month: month.clamp(1, 12),
            selected: None,
            min_date: None,
            max_date: None,
        }
    }

    #[must_use]
    pub fn with_bounds(
        mut self,
        min_date: Option<CalendarDate>,
        max_date: Option<CalendarDate>,
    ) -> Self {
        self.min_date = min_date;
        self.max_date = max_date;
        self
    }

    pub fn prev_month(&mut self) {
        if self.visible_month == 1 {
            self.visible_month = 12;
            self.visible_year -= 1;
        } else {
            self.visible_month -= 1;
        }
    }

    pub fn next_month(&mut self) {
        if self.visible_month == 12 {
            self.visible_month = 1;
            self.visible_year += 1;
        } else {
            self.visible_month += 1;
        }
    }

    /// Selects `date` if it is a valid calendar date within configured bounds.
    pub fn select_date(&mut self, date: CalendarDate) -> bool {
        if !date.is_valid() {
            return false;
        }
        if self.min_date.is_some_and(|min| date < min) {
            return false;
        }
        if self.max_date.is_some_and(|max| date > max) {
            return false;
        }
        self.selected = Some(date);
        self.visible_year = date.year;
        self.visible_month = date.month;
        true
    }

    pub fn clear_selection(&mut self) {
        self.selected = None;
    }
}

/// Interactive color picker state supporting HSV, RGB, and Hex conversions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColorPickerState {
    /// Hue in degrees `[0.0, 360.0]`.
    pub hue: f32,
    /// Saturation in `[0.0, 1.0]`.
    pub saturation: f32,
    /// Value/brightness in `[0.0, 1.0]`.
    pub value: f32,
    /// Opacity in `[0.0, 1.0]`.
    pub alpha: f32,
}

impl Default for ColorPickerState {
    fn default() -> Self {
        Self {
            hue: 0.0,
            saturation: 0.0,
            value: 1.0,
            alpha: 1.0,
        }
    }
}

impl ColorPickerState {
    #[must_use]
    pub fn from_hsv(hue: f32, saturation: f32, value: f32) -> Self {
        Self {
            hue: hue.rem_euclid(360.0),
            saturation: saturation.clamp(0.0, 1.0),
            value: value.clamp(0.0, 1.0),
            alpha: 1.0,
        }
    }

    #[must_use]
    pub fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        let mut state = Self::default();
        state.set_rgb(r, g, b);
        state
    }

    /// Parses `#RRGGBB` or `#RRGGBBAA` (leading `#` optional).
    #[must_use]
    pub fn from_hex(hex: &str) -> Option<Self> {
        let trimmed = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
        if trimmed.len() != 6 && trimmed.len() != 8 {
            return None;
        }
        let r = u8::from_str_radix(&trimmed[0..2], 16).ok()?;
        let g = u8::from_str_radix(&trimmed[2..4], 16).ok()?;
        let b = u8::from_str_radix(&trimmed[4..6], 16).ok()?;
        let a = if trimmed.len() == 8 {
            u8::from_str_radix(&trimmed[6..8], 16).ok()?
        } else {
            255
        };
        let mut state = Self::from_rgb(r, g, b);
        state.alpha = a as f32 / 255.0;
        Some(state)
    }

    pub fn set_hsv(&mut self, hue: f32, saturation: f32, value: f32) {
        self.hue = hue.rem_euclid(360.0);
        self.saturation = saturation.clamp(0.0, 1.0);
        self.value = value.clamp(0.0, 1.0);
    }

    pub fn set_alpha(&mut self, alpha: f32) {
        self.alpha = alpha.clamp(0.0, 1.0);
    }

    pub fn set_rgb(&mut self, r: u8, g: u8, b: u8) {
        let rf = r as f32 / 255.0;
        let gf = g as f32 / 255.0;
        let bf = b as f32 / 255.0;
        let max = rf.max(gf).max(bf);
        let min = rf.min(gf).min(bf);
        let delta = max - min;

        self.value = max;
        self.saturation = if max <= f32::EPSILON {
            0.0
        } else {
            delta / max
        };
        self.hue = if delta <= f32::EPSILON {
            0.0
        } else if (max - rf).abs() <= f32::EPSILON {
            60.0 * (((gf - bf) / delta).rem_euclid(6.0))
        } else if (max - gf).abs() <= f32::EPSILON {
            60.0 * (((bf - rf) / delta) + 2.0)
        } else {
            60.0 * (((rf - gf) / delta) + 4.0)
        };
    }

    #[must_use]
    pub fn to_rgb(&self) -> (u8, u8, u8) {
        let c = self.value * self.saturation;
        let h_prime = (self.hue.rem_euclid(360.0)) / 60.0;
        let x = c * (1.0 - ((h_prime.rem_euclid(2.0)) - 1.0).abs());
        let (r1, g1, b1) = if h_prime < 1.0 {
            (c, x, 0.0)
        } else if h_prime < 2.0 {
            (x, c, 0.0)
        } else if h_prime < 3.0 {
            (0.0, c, x)
        } else if h_prime < 4.0 {
            (0.0, x, c)
        } else if h_prime < 5.0 {
            (x, 0.0, c)
        } else {
            (c, 0.0, x)
        };
        let m = self.value - c;
        (
            ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        )
    }

    #[must_use]
    pub fn to_rgba(&self) -> (u8, u8, u8, u8) {
        let (r, g, b) = self.to_rgb();
        let a = (self.alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        (r, g, b, a)
    }

    #[must_use]
    pub fn to_hex(&self) -> String {
        let (r, g, b) = self.to_rgb();
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    #[must_use]
    pub fn to_hex_rgba(&self) -> String {
        let (r, g, b, a) = self.to_rgba();
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}

/// Sort direction for table columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortDirection {
    Ascending,
    Descending,
}

/// Active sort specification on a [`TableState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortColumn {
    pub column_index: usize,
    pub direction: SortDirection,
}

/// Column definition for a virtualized table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableColumn {
    pub key: String,
    pub label: String,
    pub width_px: f32,
    pub sortable: bool,
}

impl TableColumn {
    #[must_use]
    pub fn new(key: impl Into<String>, label: impl Into<String>, width_px: f32) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            width_px: width_px.max(1.0),
            sortable: true,
        }
    }

    #[must_use]
    pub fn sortable(mut self, sortable: bool) -> Self {
        self.sortable = sortable;
        self
    }
}

/// Stateful data table with column sorting, row selection, and O(1) virtual windowing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableState {
    pub columns: Vec<TableColumn>,
    pub total_rows: usize,
    pub row_height_px: u32,
    pub overscan: usize,
    pub scroll_offset_px: u32,
    pub viewport_height_px: u32,
    pub sort: Option<SortColumn>,
    pub selected_rows: BTreeSet<usize>,
    pub multi_select: bool,
}

impl TableState {
    #[must_use]
    pub fn new(
        columns: Vec<TableColumn>,
        total_rows: usize,
        row_height_px: u32,
        viewport_height_px: u32,
    ) -> Self {
        Self {
            columns,
            total_rows,
            row_height_px: row_height_px.max(1),
            overscan: 3,
            scroll_offset_px: 0,
            viewport_height_px,
            sort: None,
            selected_rows: BTreeSet::new(),
            multi_select: false,
        }
    }

    #[must_use]
    pub fn multi_select(mut self, enabled: bool) -> Self {
        self.multi_select = enabled;
        self
    }

    /// Cycles sort state for a sortable column: Ascending -> Descending -> None.
    pub fn toggle_sort(&mut self, column_index: usize) -> bool {
        if !self.columns.get(column_index).is_some_and(|c| c.sortable) {
            return false;
        }
        self.sort = match self.sort {
            Some(SortColumn {
                column_index: idx,
                direction: SortDirection::Ascending,
            }) if idx == column_index => Some(SortColumn {
                column_index,
                direction: SortDirection::Descending,
            }),
            Some(SortColumn {
                column_index: idx,
                direction: SortDirection::Descending,
            }) if idx == column_index => None,
            _ => Some(SortColumn {
                column_index,
                direction: SortDirection::Ascending,
            }),
        };
        true
    }

    pub fn select_row(&mut self, row: usize) -> bool {
        if row >= self.total_rows {
            return false;
        }
        if !self.multi_select {
            self.selected_rows.clear();
        }
        self.selected_rows.insert(row);
        true
    }

    pub fn toggle_row(&mut self, row: usize) -> bool {
        if row >= self.total_rows {
            return false;
        }
        if self.selected_rows.contains(&row) {
            self.selected_rows.remove(&row);
        } else {
            if !self.multi_select {
                self.selected_rows.clear();
            }
            self.selected_rows.insert(row);
        }
        true
    }

    pub fn clear_selection(&mut self) {
        self.selected_rows.clear();
    }

    pub fn scroll_to_row(&mut self, row: usize) {
        if self.total_rows == 0 {
            self.scroll_offset_px = 0;
            return;
        }
        let max_scroll = ((self.total_rows as u64).saturating_mul(self.row_height_px as u64))
            .saturating_sub(self.viewport_height_px as u64)
            .min(u32::MAX as u64) as u32;
        let raw = (row.min(self.total_rows - 1) as u64)
            .saturating_mul(self.row_height_px as u64)
            .min(u32::MAX as u64) as u32;
        self.scroll_offset_px = raw.min(max_scroll);
    }

    #[must_use]
    pub fn visible_range(&self) -> VirtualRange {
        if self.total_rows == 0 {
            return VirtualRange {
                start: 0,
                end: 0,
                offset_y: 0,
            };
        }
        let first_visible = (self.scroll_offset_px / self.row_height_px) as usize;
        let visible_count = (self.viewport_height_px / self.row_height_px) as usize + 1;
        let start = first_visible
            .saturating_sub(self.overscan)
            .min(self.total_rows);
        let end = (first_visible + visible_count + self.overscan).min(self.total_rows);
        VirtualRange {
            start,
            end,
            offset_y: (start as u32).saturating_mul(self.row_height_px),
        }
    }
}

/// Active drag-and-drop gesture state for reorderable lists and drop targets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DragDropState {
    pub active_item_id: Option<String>,
    pub source_index: Option<usize>,
    pub hover_target_index: Option<usize>,
    pub pointer_x: f32,
    pub pointer_y: f32,
}

impl DragDropState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_drag(&mut self, item_id: impl Into<String>, source_index: usize, x: f32, y: f32) {
        self.active_item_id = Some(item_id.into());
        self.source_index = Some(source_index);
        self.hover_target_index = Some(source_index);
        self.pointer_x = x;
        self.pointer_y = y;
    }

    pub fn update_pointer(&mut self, x: f32, y: f32, hover_target: Option<usize>) {
        if self.is_dragging() {
            self.pointer_x = x;
            self.pointer_y = y;
            self.hover_target_index = hover_target;
        }
    }

    /// Completes the drag and returns `(item_id, source_index, target_index)`.
    pub fn drop(&mut self) -> Option<(String, usize, usize)> {
        let item_id = self.active_item_id.take()?;
        let source = self.source_index.take()?;
        let target = self.hover_target_index.take().unwrap_or(source);
        Some((item_id, source, target))
    }

    pub fn cancel(&mut self) {
        self.active_item_id = None;
        self.source_index = None;
        self.hover_target_index = None;
    }

    #[must_use]
    pub fn is_dragging(&self) -> bool {
        self.active_item_id.is_some()
    }

    /// Moves an element inside `items` from `from` to `to` safely.
    pub fn reorder<T>(items: &mut Vec<T>, from: usize, to: usize) -> bool {
        if from >= items.len() || to >= items.len() {
            return false;
        }
        if from != to {
            let item = items.remove(from);
            items.insert(to, item);
        }
        true
    }
}
