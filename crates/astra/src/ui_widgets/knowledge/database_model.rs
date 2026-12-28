//! Typed database collection model for Notion-style multi-view projections.
//!
//! Stores typed property columns, records, filter/sort/group specs, aggregations,
//! Kanban drag-group mutations, and Timeline date-range shifts.

use astra_style_layout::Color;
use std::collections::BTreeMap;

/// Schema type of a database column/property.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PropertyType {
    Text,
    Number,
    Select,
    MultiSelect,
    Checkbox,
    DateRange,
    Status,
    Url,
    Rating,
}

/// Typed value stored in a record cell.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyValue {
    Empty,
    Text(String),
    Number(f64),
    Select(String),
    MultiSelect(Vec<String>),
    Checkbox(bool),
    /// `(start_day_of_month, end_day_of_month)` in `1..=31` for compact GUI scheduling.
    DateRange { start_day: u8, end_day: u8 },
    Rating(u8),
}

impl PropertyValue {
    #[must_use]
    pub fn display_string(&self) -> String {
        match self {
            Self::Empty => "—".into(),
            Self::Text(s) | Self::Select(s) => s.clone(),
            Self::Number(n) => format!("{n:.1}"),
            Self::MultiSelect(v) => v.join(", "),
            Self::Checkbox(b) => if *b { "[x]" } else { "[ ]" }.into(),
            Self::DateRange { start_day, end_day } => format!("Day {start_day}–{end_day}"),
            Self::Rating(r) => "★".repeat((*r).min(5) as usize),
        }
    }

    #[must_use]
    pub fn as_group_key(&self) -> String {
        match self {
            Self::Select(s) | Self::Text(s) if !s.is_empty() => s.clone(),
            Self::Checkbox(true) => "Done".into(),
            Self::Checkbox(false) => "Open".into(),
            _ => "Unassigned".into(),
        }
    }
}

/// Column definition inside a [`DatabaseCollection`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatabaseColumn {
    pub id: String,
    pub title: String,
    pub kind: PropertyType,
}

/// Single row / page inside a [`DatabaseCollection`].
#[derive(Debug, Clone, PartialEq)]
pub struct DatabaseRecord {
    pub id: u64,
    pub title: String,
    pub cover_color: Color,
    pub values: BTreeMap<String, PropertyValue>,
}

/// Built-in Notion database view projection modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DatabaseViewKind {
    #[default]
    Table,
    Board,
    Timeline,
    Calendar,
    Gallery,
}

/// Footer aggregation rule for a table column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnAggregation {
    Count,
    Sum,
    Average,
    CheckedPercent,
}

/// Active view filter, sort, and grouping specification.
#[derive(Debug, Clone, Default)]
pub struct DatabaseViewSpec {
    pub active_view: DatabaseViewKind,
    pub search_query: String,
    pub group_by_column: Option<String>,
    pub date_column: Option<String>,
    pub sort_by_column: Option<(String, bool)>,
}

/// In-memory typed database collection rendered by any projection view.
#[derive(Debug, Clone)]
pub struct DatabaseCollection {
    pub name: String,
    pub columns: Vec<DatabaseColumn>,
    pub records: Vec<DatabaseRecord>,
    next_id: u64,
}

impl DatabaseCollection {
    #[must_use]
    pub fn new(name: impl Into<String>, columns: Vec<DatabaseColumn>) -> Self {
        Self {
            name: name.into(),
            columns,
            records: Vec::new(),
            next_id: 1,
        }
    }

    pub fn add_record(
        &mut self,
        title: impl Into<String>,
        cover_color: Color,
        values: BTreeMap<String, PropertyValue>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.records.push(DatabaseRecord {
            id,
            title: title.into(),
            cover_color,
            values,
        });
        id
    }

    /// Returns records matching `spec` (search filter + sort).
    #[must_use]
    pub fn query(&self, spec: &DatabaseViewSpec) -> Vec<&DatabaseRecord> {
        let q = spec.search_query.trim().to_ascii_lowercase();
        let mut out: Vec<&DatabaseRecord> = self
            .records
            .iter()
            .filter(|r| {
                q.is_empty()
                    || r.title.to_ascii_lowercase().contains(&q)
                    || r.values
                        .values()
                        .any(|v| v.display_string().to_ascii_lowercase().contains(&q))
            })
            .collect();

        if let Some((col, ascending)) = &spec.sort_by_column {
            out.sort_by(|a, b| {
                let va = a.values.get(col).map_or(String::new(), PropertyValue::display_string);
                let vb = b.values.get(col).map_or(String::new(), PropertyValue::display_string);
                if *ascending { va.cmp(&vb) } else { vb.cmp(&va) }
            });
        }
        out
    }

    /// Computes a footer aggregation over `column_id`.
    #[must_use]
    pub fn aggregate(&self, column_id: &str, agg: ColumnAggregation) -> f64 {
        match agg {
            ColumnAggregation::Count => self.records.len() as f64,
            ColumnAggregation::Sum => self
                .records
                .iter()
                .filter_map(|r| match r.values.get(column_id) {
                    Some(PropertyValue::Number(n)) => Some(*n),
                    _ => None,
                })
                .sum(),
            ColumnAggregation::Average => {
                let nums: Vec<f64> = self
                    .records
                    .iter()
                    .filter_map(|r| match r.values.get(column_id) {
                        Some(PropertyValue::Number(n)) => Some(*n),
                        _ => None,
                    })
                    .collect();
                if nums.is_empty() { 0.0 } else { nums.iter().sum::<f64>() / nums.len() as f64 }
            }
            ColumnAggregation::CheckedPercent => {
                if self.records.is_empty() {
                    return 0.0;
                }
                let checked = self
                    .records
                    .iter()
                    .filter(|r| matches!(r.values.get(column_id), Some(PropertyValue::Checkbox(true))))
                    .count();
                (checked as f64 / self.records.len() as f64) * 100.0
            }
        }
    }

    /// Kanban drag-and-drop mutation: moves `record_id` into `target_group`.
    pub fn move_card_to_group(&mut self, record_id: u64, group_col: &str, target_group: &str) -> bool {
        let Some(rec) = self.records.iter_mut().find(|r| r.id == record_id) else {
            return false;
        };
        rec.values
            .insert(group_col.to_string(), PropertyValue::Select(target_group.to_string()));
        true
    }

    /// Timeline drag/resize mutation: shifts a record's date range by `delta_days`.
    pub fn shift_record_dates(&mut self, record_id: u64, date_col: &str, delta_days: i16) -> bool {
        let Some(rec) = self.records.iter_mut().find(|r| r.id == record_id) else {
            return false;
        };
        if let Some(PropertyValue::DateRange { start_day, end_day }) = rec.values.get_mut(date_col) {
            let s = (*start_day as i16 + delta_days).clamp(1, 31) as u8;
            let e = (*end_day as i16 + delta_days).clamp(s as i16, 31) as u8;
            *start_day = s;
            *end_day = e;
            return true;
        }
        false
    }
}
