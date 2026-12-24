//! UI-facing reload outcomes; invalid edits never replace the last working values.
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Approximate source location attached to a rejected hot-reload edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReloadLocation {
    /// 1-based line number in the edited file (or compiled file for removed items).
    pub line: usize,
    /// 1-based column number when reported by the parser.
    pub column: Option<usize>,
    /// Declaration associated with the rejection (for example `fn build`).
    pub symbol: Option<String>,
}

impl std::fmt::Display for ReloadLocation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(symbol) = &self.symbol {
            write!(f, "{symbol} ")?;
        }
        match self.column {
            Some(col) => write!(f, "(line {}, col {col})", self.line),
            None => write!(f, "(line {})", self.line),
        }
    }
}

/// What the developer needs to fix before a rejected save can apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadIssue {
    /// Invalid Rust syntax or an unsupported literal value.
    InvalidSource(String),
    /// The edit changes code beyond the literal-reload contract.
    RebuildRequired,
    /// The file cannot be read or its directory cannot be watched.
    Unavailable(String),
}

impl std::fmt::Display for ReloadIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSource(message) | Self::Unavailable(message) => f.write_str(message),
            Self::RebuildRequired => f.write_str(
                "Edit changes Rust code outside supported view literals. Rebuild to apply.",
            ),
        }
    }
}

impl std::error::Error for ReloadIssue {}

/// Changed functions in one registered source module, including reverts to defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReloadUpdate {
    pub path: PathBuf,
    pub components: Vec<String>,
}

/// A rejected module leaves its previous values intact; other modules can still apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReloadRejection {
    pub path: PathBuf,
    pub issue: ReloadIssue,
    pub location: Option<ReloadLocation>,
}

impl std::fmt::Display for ReloadRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.location {
            Some(loc) => write!(f, "{} {loc}: {}", self.path.display(), self.issue),
            None => write!(f, "{}: {}", self.path.display(), self.issue),
        }
    }
}

/// One drain of pending edits, including timestamps to measure notification-to-present latency.
#[derive(Debug, Default)]
pub struct ReloadReport {
    pub updated: Vec<ReloadUpdate>,
    pub rejected: Vec<ReloadRejection>,
    /// Live hosts that rendered a changed component in their latest successful scope.
    pub affected_surfaces: Vec<super::SurfaceId>,
    /// Time spent draining and applying on the UI thread, excluding parsing and drawing.
    pub apply_duration: Duration,
    /// Earliest watcher timestamp among edits that actually updated a module in this report.
    pub first_noticed_at: Option<Instant>,
    /// Time from the earliest filesystem notification until this report finished applying.
    pub notification_to_apply: Option<Duration>,
}

impl ReloadReport {
    #[must_use]
    pub fn changed(&self) -> bool {
        !self.updated.is_empty()
    }

    /// Elapsed time since the earliest applied filesystem notification.
    /// Call after presenting the repainted frame to record notification-to-present latency.
    #[must_use]
    pub fn elapsed_since_notification(&self) -> Option<Duration> {
        self.first_noticed_at.map(|noticed| noticed.elapsed())
    }
}
