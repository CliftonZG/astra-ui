//! Structured Log Stream Explorer & Severity Histogram.

use crate::ui::{container, hstack, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// Log severity level ordered from most verbose to most critical.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Debug = 0,
    Info = 1,
    Warn = 2,
    Error = 3,
}

impl LogLevel {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }

    #[must_use]
    pub const fn tint(self) -> Color {
        match self {
            Self::Debug => Color::rgba(0.24, 0.27, 0.34, 0.55),
            Self::Info => Color::rgba(0.16, 0.32, 0.48, 0.55),
            Self::Warn => Color::rgba(0.48, 0.36, 0.12, 0.65),
            Self::Error => Color::rgba(0.54, 0.16, 0.20, 0.70),
        }
    }
}

/// One structured log entry linked optionally to a distributed trace ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRecord {
    pub id: u64,
    pub timestamp: String,
    pub level: LogLevel,
    pub service: String,
    pub message: String,
    pub trace_id: Option<String>,
}

/// Stateful structured log explorer model.
#[derive(Debug, Clone)]
pub struct LogExplorerState {
    pub records: Vec<LogRecord>,
    pub min_level: LogLevel,
    pub service_filter: Option<String>,
    pub search_query: String,
}

impl LogExplorerState {
    #[must_use]
    pub fn new(records: Vec<LogRecord>) -> Self {
        Self {
            records,
            min_level: LogLevel::Debug,
            service_filter: None,
            search_query: String::new(),
        }
    }

    #[must_use]
    pub fn filtered_records(&self) -> Vec<&LogRecord> {
        let q = self.search_query.trim().to_ascii_lowercase();
        self.records
            .iter()
            .filter(|r| r.level >= self.min_level)
            .filter(|r| match &self.service_filter {
                Some(svc) => &r.service == svc,
                None => true,
            })
            .filter(|r| {
                q.is_empty()
                    || r.message.to_ascii_lowercase().contains(&q)
                    || r.service.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    /// Returns `[debug, info, warn, error]` counts across all loaded records.
    #[must_use]
    pub fn level_counts(&self) -> [usize; 4] {
        let mut counts = [0_usize; 4];
        for r in &self.records {
            counts[r.level as usize] += 1;
        }
        counts
    }
}

/// Renders severity summary pills and filtered structured log rows.
#[must_use]
pub fn log_explorer_view(state: &LogExplorerState, theme: &ThemeTokens) -> impl View {
    let counts = state.level_counts();
    let summary = hstack(8.0)
        .push(container(Text::new(format!("DEBUG: {}", counts[0])).font_size(10.5)).pad(4.0).rounded(4.0).background(LogLevel::Debug.tint()))
        .push(container(Text::new(format!("INFO: {}", counts[1])).font_size(10.5)).pad(4.0).rounded(4.0).background(LogLevel::Info.tint()))
        .push(container(Text::new(format!("WARN: {}", counts[2])).font_size(10.5)).pad(4.0).rounded(4.0).background(LogLevel::Warn.tint()))
        .push(container(Text::new(format!("ERROR: {}", counts[3])).font_size(10.5)).pad(4.0).rounded(4.0).background(LogLevel::Error.tint()));

    let rows = state.filtered_records();
    let mut col = vstack(5.0)
        .push(Text::new(format!("Structured Logs ({} shown, min: {})", rows.len(), state.min_level.label())).font_size(13.0))
        .push(summary);

    for r in rows.iter().take(10) {
        let tid = r.trace_id.as_deref().unwrap_or("-");
        col = col.push(
            container(
                hstack(10.0)
                    .push(Text::new(&r.timestamp).font_size(10.5))
                    .push(Text::new(r.level.label()).font_size(10.5))
                    .push(Text::new(&r.service).font_size(11.0))
                    .push(Text::new(&r.message).font_size(11.5))
                    .push(Text::new(format!("[trace:{tid}]")).font_size(10.0)),
            )
            .pad(5.0)
            .rounded(4.0)
            .background(r.level.tint()),
        );
    }

    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
