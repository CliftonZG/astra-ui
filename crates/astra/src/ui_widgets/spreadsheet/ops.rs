//! High-level spreadsheet operations: Excel drag-fill (with relative formula shifting),
//! range sorting, pivot group-by summary, and CSV export.

use super::formula::recalculate_sheet;
use super::model::{CellCoord, CellRange, CellValue, SheetGrid};
use std::collections::BTreeMap;

/// Shifts all unanchored `A1` cell references inside a formula by `(d_row, d_col)`.
#[must_use]
pub fn shift_formula_refs(raw: &str, d_row: isize, d_col: isize) -> String {
    if !raw.trim_start().starts_with('=') {
        return raw.to_string();
    }
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_string = !in_string;
            out.push('"');
            i += 1;
            continue;
        }
        if !in_string && (b.is_ascii_alphabetic() || b == b'$') {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'$') {
                i += 1;
            }
            let token = &raw[start..i];
            let is_fn_call = bytes.get(i) == Some(&b'(');
            if !is_fn_call {
                if let Some(coord) = CellCoord::parse_a1(token) {
                    let col_abs = token.starts_with('$');
                    let row_abs = token[1..].contains('$');
                    let new_r = if row_abs {
                        coord.row
                    } else {
                        (coord.row as isize + d_row).max(0) as usize
                    };
                    let new_c = if col_abs {
                        coord.col
                    } else {
                        (coord.col as isize + d_col).max(0) as usize
                    };
                    if col_abs {
                        out.push('$');
                    }
                    out.push_str(&CellCoord::col_label(new_c));
                    if row_abs {
                        out.push('$');
                    }
                    out.push_str(&(new_r + 1).to_string());
                    continue;
                }
            }
            out.push_str(token);
        } else {
            out.push(b as char);
            i += 1;
        }
    }
    out
}

/// Performs an Excel-style drag-fill from `source` downward or rightward into `target`,
/// shifting relative formula references and auto-incrementing numeric literals.
pub fn drag_fill(grid: &mut SheetGrid, source: CellCoord, target: CellRange) {
    let src_raw = grid.raw_at(source).to_string();
    let src_fmt = grid.cells.get(&source).map(|c| c.format).unwrap_or_default();
    let src_num = src_raw.trim().parse::<f64>().ok();

    for coord in target.cells() {
        if coord == source {
            continue;
        }
        let d_row = coord.row as isize - source.row as isize;
        let d_col = coord.col as isize - source.col as isize;
        let next_raw = if src_raw.trim_start().starts_with('=') {
            shift_formula_refs(&src_raw, d_row, d_col)
        } else if let Some(n) = src_num {
            let step = if d_row != 0 { d_row } else { d_col } as f64;
            format!("{}", n + step)
        } else {
            src_raw.clone()
        };
        grid.set_raw(coord, next_raw);
        grid.set_format(coord, src_fmt);
    }
    recalculate_sheet(grid);
}

/// One aggregated group row in a pivot summary.
#[derive(Debug, Clone, PartialEq)]
pub struct PivotRow {
    pub group: String,
    pub count: usize,
    pub sum: f64,
    pub avg: f64,
}

/// Computes a group-by pivot summary over `start_row..=end_row`, grouping by `group_col`
/// and aggregating numeric values from `value_col`.
#[must_use]
pub fn pivot_summary(
    grid: &SheetGrid,
    start_row: usize,
    end_row: usize,
    group_col: usize,
    value_col: usize,
) -> Vec<PivotRow> {
    let mut acc: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    for r in start_row..=end_row {
        let key = match grid.value_at(CellCoord::new(r, group_col)) {
            CellValue::Text(s) if !s.trim().is_empty() => s.clone(),
            CellValue::Number(n) => format!("{n}"),
            CellValue::Bool(b) => b.to_string(),
            _ => continue,
        };
        let val = grid.value_at(CellCoord::new(r, value_col)).as_number().unwrap_or(0.0);
        let entry = acc.entry(key).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 += val;
    }
    acc.into_iter()
        .map(|(group, (count, sum))| PivotRow {
            group,
            count,
            sum,
            avg: if count > 0 { sum / count as f64 } else { 0.0 },
        })
        .collect()
}

/// Exports the populated bounding box of `grid` to RFC-4180 CSV text.
#[must_use]
pub fn export_sheet_csv(grid: &SheetGrid) -> String {
    let Some((max_r, max_c)) = grid.cells.keys().fold(None, |acc: Option<(usize, usize)>, c| {
        Some(match acc {
            None => (c.row, c.col),
            Some((mr, mc)) => (mr.max(c.row), mc.max(c.col)),
        })
    }) else {
        return String::new();
    };
    let mut lines = Vec::with_capacity(max_r + 1);
    for r in 0..=max_r {
        let mut cols = Vec::with_capacity(max_c + 1);
        for c in 0..=max_c {
            let text = grid
                .cells
                .get(&CellCoord::new(r, c))
                .map_or_else(String::new, |rec| rec.formatted_display());
            if text.contains(',') || text.contains('"') || text.contains('\n') {
                cols.push(format!("\"{}\"", text.replace('"', "\"\"")));
            } else {
                cols.push(text);
            }
        }
        lines.push(cols.join(","));
    }
    lines.join("\n")
}
