//! SQL Query Result Grid, JSONB/Row Inspector, and CSV Export.

use crate::ui::{container, hstack, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// Typed cell value returned by a SQL query.
#[derive(Debug, Clone, PartialEq)]
pub enum SqlCell {
    Null,
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
    Json(String),
}

impl SqlCell {
    #[must_use]
    pub fn display(&self) -> String {
        match self {
            Self::Null => "NULL".into(),
            Self::Int(v) => v.to_string(),
            Self::Float(v) => format!("{v:.2}"),
            Self::Text(s) | Self::Json(s) => s.clone(),
            Self::Bool(b) => b.to_string(),
        }
    }
}

/// Tabular SQL result set with row selection and CSV export.
#[derive(Debug, Clone)]
pub struct SqlResultSet {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<SqlCell>>,
    pub elapsed_ms: f64,
    pub selected_row: Option<usize>,
}

impl SqlResultSet {
    #[must_use]
    pub fn new(columns: Vec<String>, rows: Vec<Vec<SqlCell>>, elapsed_ms: f64) -> Self {
        let selected_row = if rows.is_empty() { None } else { Some(0) };
        Self { columns, rows, elapsed_ms, selected_row }
    }

    #[must_use]
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    pub fn selected_row_pairs(&self) -> Vec<(&str, String)> {
        let Some(idx) = self.selected_row else {
            return Vec::new();
        };
        let Some(row) = self.rows.get(idx) else {
            return Vec::new();
        };
        self.columns
            .iter()
            .zip(row.iter())
            .map(|(col, val)| (col.as_str(), val.display()))
            .collect()
    }

    /// Exports the result set as RFC-4180 CSV text.
    #[must_use]
    pub fn export_csv(&self) -> String {
        let mut out = String::new();
        out.push_str(&self.columns.join(","));
        out.push('\n');
        for row in &self.rows {
            let line: Vec<String> = row
                .iter()
                .map(|c| {
                    let s = c.display();
                    if s.contains(',') || s.contains('"') {
                        format!("\"{}\"", s.replace('"', "\"\""))
                    } else {
                        s
                    }
                })
                .collect();
            out.push_str(&line.join(","));
            out.push('\n');
        }
        out
    }
}

/// Renders the SQL result grid with active-row highlighting.
#[must_use]
pub fn sql_result_grid_view(res: &SqlResultSet, theme: &ThemeTokens) -> impl View {
    let mut col = vstack(4.0).push(
        Text::new(format!("Results — {} rows ({:.2} ms)", res.row_count(), res.elapsed_ms)).font_size(13.0),
    );
    let mut hdr = hstack(14.0);
    for c in &res.columns {
        hdr = hdr.push(Text::new(c).font_size(11.0));
    }
    col = col.push(container(hdr).pad(5.0).rounded(4.0).background(theme.background));

    for (idx, row) in res.rows.iter().enumerate().take(10) {
        let active = res.selected_row == Some(idx);
        let bg = if active {
            Color::rgba(0.20, 0.36, 0.58, 0.65)
        } else {
            theme.background
        };
        let mut r = hstack(14.0);
        for cell in row {
            r = r.push(Text::new(cell.display()).font_size(11.0));
        }
        col = col.push(container(r).pad(5.0).rounded(4.0).background(bg));
    }

    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}

/// Renders the side JSONB / record key-value inspector for the selected row.
#[must_use]
pub fn row_inspector_view(res: &SqlResultSet, theme: &ThemeTokens) -> impl View {
    let mut col = vstack(5.0).push(Text::new("Row / JSONB Inspector").font_size(13.0));
    let pairs = res.selected_row_pairs();
    if pairs.is_empty() {
        col = col.push(Text::new("No row selected").font_size(11.5));
    } else {
        for (k, v) in pairs {
            col = col.push(
                container(Text::new(format!("{k}: {v}")).font_size(11.0))
                    .pad(5.0)
                    .rounded(4.0)
                    .background(theme.background),
            );
        }
    }
    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
