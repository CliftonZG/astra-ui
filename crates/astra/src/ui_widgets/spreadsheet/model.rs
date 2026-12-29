//! Core spreadsheet data model: sparse 1M+ row grid, A1 coordinates, ranges,
//! cell values, number formatting, and conditional formatting rules.

use astra_style_layout::Color;
use std::collections::BTreeMap;
use std::fmt;

/// Zero-based `(row, col)` cell coordinate with Excel `A1` parsing & formatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CellCoord {
    pub row: usize,
    pub col: usize,
}

impl CellCoord {
    #[must_use]
    pub const fn new(row: usize, col: usize) -> Self {
        Self { row, col }
    }

    /// Formats a 0-based column index as Excel column letters (`0 -> "A"`, `25 -> "Z"`, `26 -> "AA"`).
    #[must_use]
    pub fn col_label(mut col: usize) -> String {
        let mut chars = Vec::new();
        loop {
            let rem = col % 26;
            chars.push((b'A' + rem as u8) as char);
            if col < 26 {
                break;
            }
            col = col / 26 - 1;
        }
        chars.reverse();
        chars.into_iter().collect()
    }

    /// Formats this coordinate in Excel `A1` notation (1-based row).
    #[must_use]
    pub fn to_a1(self) -> String {
        format!("{}{}", Self::col_label(self.col), self.row + 1)
    }

    /// Parses an `A1`-style reference (e.g., `"B12"`, `"AA3"`, case-insensitive).
    #[must_use]
    pub fn parse_a1(raw: &str) -> Option<Self> {
        let s = raw.trim().trim_start_matches('$');
        let bytes = s.as_bytes();
        let mut idx = 0;
        let mut col: usize = 0;
        let mut saw_col = false;
        while idx < bytes.len() && bytes[idx].is_ascii_alphabetic() {
            let c = bytes[idx].to_ascii_uppercase();
            col = col.checked_mul(26)?.checked_add((c - b'A') as usize + 1)?;
            saw_col = true;
            idx += 1;
        }
        if !saw_col || idx >= bytes.len() {
            return None;
        }
        if bytes[idx] == b'$' {
            idx += 1;
        }
        let row_str = &s[idx..];
        if row_str.is_empty() || !row_str.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let row_1based: usize = row_str.parse().ok()?;
        if row_1based == 0 {
            return None;
        }
        Some(Self {
            row: row_1based - 1,
            col: col - 1,
        })
    }
}

impl fmt::Display for CellCoord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_a1())
    }
}

/// Inclusive rectangular range of cells (`start` to `end`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellRange {
    pub start: CellCoord,
    pub end: CellCoord,
}

impl CellRange {
    #[must_use]
    pub const fn new(start: CellCoord, end: CellCoord) -> Self {
        Self { start, end }
    }

    /// Returns `(min_row, min_col, max_row, max_col)`.
    #[must_use]
    pub fn bounds(self) -> (usize, usize, usize, usize) {
        (
            self.start.row.min(self.end.row),
            self.start.col.min(self.end.col),
            self.start.row.max(self.end.row),
            self.start.col.max(self.end.col),
        )
    }

    #[must_use]
    pub fn contains(self, coord: CellCoord) -> bool {
        let (r0, c0, r1, c1) = self.bounds();
        coord.row >= r0 && coord.row <= r1 && coord.col >= c0 && coord.col <= c1
    }

    /// Iterates every cell in row-major order.
    #[must_use]
    pub fn cells(self) -> Vec<CellCoord> {
        let (r0, c0, r1, c1) = self.bounds();
        let mut out = Vec::with_capacity((r1 - r0 + 1) * (c1 - c0 + 1));
        for r in r0..=r1 {
            for c in c0..=c1 {
                out.push(CellCoord::new(r, c));
            }
        }
        out
    }

    /// Parses `"A1:C5"` or a single cell `"B2"`.
    #[must_use]
    pub fn parse_a1(raw: &str) -> Option<Self> {
        if let Some((a, b)) = raw.split_once(':') {
            Some(Self::new(CellCoord::parse_a1(a)?, CellCoord::parse_a1(b)?))
        } else {
            let c = CellCoord::parse_a1(raw)?;
            Some(Self::new(c, c))
        }
    }
}

/// Formula evaluation errors matching Excel/Sheets conventions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellError {
    DivZero,
    Cycle,
    Ref,
    Name(String),
    Parse(String),
    Value,
}

impl fmt::Display for CellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DivZero => f.write_str("#DIV/0!"),
            Self::Cycle => f.write_str("#CYCLE!"),
            Self::Ref => f.write_str("#REF!"),
            Self::Name(n) => write!(f, "#NAME?({n})"),
            Self::Parse(_) => f.write_str("#PARSE!"),
            Self::Value => f.write_str("#VALUE!"),
        }
    }
}

/// Evaluated value of a spreadsheet cell.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum CellValue {
    #[default]
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(CellError),
}

impl CellValue {
    #[must_use]
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            Self::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Number(n) => *n != 0.0,
            Self::Text(s) => !s.is_empty(),
            _ => false,
        }
    }
}

/// Numeric display formatting preset for a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NumberFormat {
    #[default]
    General,
    Currency,
    Percent,
    Decimals(u8),
}

/// Visual formatting attached to a cell.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CellFormat {
    pub number: NumberFormat,
    pub bold: bool,
    pub fill: Option<Color>,
    pub text_color: Option<Color>,
}

/// Conditional formatting rule evaluated against a cell's numeric/text value.
#[derive(Debug, Clone, PartialEq)]
pub enum ConditionalRule {
    GreaterThan {
        range: CellRange,
        threshold: f64,
        fill: Color,
    },
    LessThan {
        range: CellRange,
        threshold: f64,
        fill: Color,
    },
    DataBar {
        range: CellRange,
        max_value: f64,
        color: Color,
    },
}

/// Stored record for a single populated cell in a sparse [`SheetGrid`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CellRecord {
    /// Raw user input (`"42"`, `"Hello"`, `"=SUM(B2:B5)"`).
    pub raw: String,
    /// Last evaluated value.
    pub value: CellValue,
    /// Optional explicit cell format.
    pub format: CellFormat,
}

impl CellRecord {
    #[must_use]
    pub fn formatted_display(&self) -> String {
        match &self.value {
            CellValue::Empty => String::new(),
            CellValue::Text(s) => s.clone(),
            CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
            CellValue::Error(e) => e.to_string(),
            CellValue::Number(n) => match self.format.number {
                NumberFormat::General => {
                    if (n.fract()).abs() < 1e-9 && n.abs() < 1e12 {
                        format!("{:.0}", n)
                    } else {
                        format!("{:.2}", n)
                    }
                }
                NumberFormat::Currency => format!("${:.2}", n),
                NumberFormat::Percent => format!("{:.1}%", n * 100.0),
                NumberFormat::Decimals(d) => format!("{:.*}", d as usize, n),
            },
        }
    }
}

/// Sparse virtualized spreadsheet grid supporting frozen panes, selection, and conditional rules.
#[derive(Debug, Clone)]
pub struct SheetGrid {
    pub name: String,
    pub total_rows: usize,
    pub total_cols: usize,
    pub default_col_width: f32,
    pub default_row_height: f32,
    pub col_widths: BTreeMap<usize, f32>,
    pub row_heights: BTreeMap<usize, f32>,
    pub frozen_rows: usize,
    pub frozen_cols: usize,
    pub scroll_row: usize,
    pub scroll_col: usize,
    pub active_cell: CellCoord,
    pub selection: CellRange,
    pub cells: BTreeMap<CellCoord, CellRecord>,
    pub rules: Vec<ConditionalRule>,
}

impl SheetGrid {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        let origin = CellCoord::new(0, 0);
        Self {
            name: name.into(),
            total_rows: 1_000_000,
            total_cols: 16_384,
            default_col_width: 112.0,
            default_row_height: 28.0,
            col_widths: BTreeMap::new(),
            row_heights: BTreeMap::new(),
            frozen_rows: 1,
            frozen_cols: 0,
            scroll_row: 0,
            scroll_col: 0,
            active_cell: origin,
            selection: CellRange::new(origin, origin),
            cells: BTreeMap::new(),
            rules: Vec::new(),
        }
    }

    #[must_use]
    pub fn col_width(&self, col: usize) -> f32 {
        self.col_widths.get(&col).copied().unwrap_or(self.default_col_width)
    }

    #[must_use]
    pub fn row_height(&self, row: usize) -> f32 {
        self.row_heights.get(&row).copied().unwrap_or(self.default_row_height)
    }

    /// Sets raw input on `coord` and parses literal values immediately.
    /// Call [`crate::ui_widgets::spreadsheet::recalculate_sheet`] to evaluate formulas and DAG dependents.
    pub fn set_raw(&mut self, coord: CellCoord, raw: impl Into<String>) {
        let raw = raw.into();
        let entry = self.cells.entry(coord).or_default();
        entry.raw = raw.clone();
        if !raw.trim_start().starts_with('=') {
            entry.value = parse_literal(&raw);
        }
    }

    /// Sets formatting on `coord`.
    pub fn set_format(&mut self, coord: CellCoord, format: CellFormat) {
        self.cells.entry(coord).or_default().format = format;
    }

    #[must_use]
    pub fn value_at(&self, coord: CellCoord) -> &CellValue {
        self.cells
            .get(&coord)
            .map_or(&CellValue::Empty, |c| &c.value)
    }

    #[must_use]
    pub fn raw_at(&self, coord: CellCoord) -> &str {
        self.cells.get(&coord).map_or("", |c| c.raw.as_str())
    }

    /// Evaluates conditional formatting fill & optional data-bar fraction (`0.0..=1.0`) for `coord`.
    #[must_use]
    pub fn conditional_visual(&self, coord: CellCoord) -> (Option<Color>, Option<(f32, Color)>) {
        let val = self.value_at(coord).as_number();
        let mut fill = None;
        let mut bar = None;
        for rule in &self.rules {
            match rule {
                ConditionalRule::GreaterThan { range, threshold, fill: c }
                    if range.contains(coord) && val.is_some_and(|v| v > *threshold) =>
                {
                    fill = Some(*c);
                }
                ConditionalRule::LessThan { range, threshold, fill: c }
                    if range.contains(coord) && val.is_some_and(|v| v < *threshold) =>
                {
                    fill = Some(*c);
                }
                ConditionalRule::DataBar { range, max_value, color }
                    if range.contains(coord) && *max_value > 0.0 =>
                {
                    if let Some(v) = val {
                        let frac = (v / *max_value).clamp(0.0, 1.0) as f32;
                        bar = Some((frac, *color));
                    }
                }
                _ => {}
            }
        }
        (fill, bar)
    }
}

/// Parses a non-formula string into a literal [`CellValue`].
#[must_use]
pub fn parse_literal(raw: &str) -> CellValue {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return CellValue::Empty;
    }
    if trimmed.eq_ignore_ascii_case("true") {
        return CellValue::Bool(true);
    }
    if trimmed.eq_ignore_ascii_case("false") {
        return CellValue::Bool(false);
    }
    if let Ok(n) = trimmed.parse::<f64>() {
        return CellValue::Number(n);
    }
    CellValue::Text(raw.to_string())
}
