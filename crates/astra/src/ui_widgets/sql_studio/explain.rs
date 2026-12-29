//! EXPLAIN ANALYZE Query Execution Plan Visualizer with Bottleneck & Skew Detection.

use crate::ui::{container, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// Physical SQL execution operator kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanNodeKind {
    SeqScan,
    IndexScan,
    HashJoin,
    NestedLoop,
    Sort,
    Aggregate,
    Limit,
}

impl PlanNodeKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SeqScan => "Seq Scan",
            Self::IndexScan => "Index Scan",
            Self::HashJoin => "Hash Join",
            Self::NestedLoop => "Nested Loop",
            Self::Sort => "Sort",
            Self::Aggregate => "Aggregate",
            Self::Limit => "Limit",
        }
    }
}

/// One node in an `EXPLAIN ANALYZE` execution plan tree.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanNode {
    pub id: u64,
    pub parent_id: Option<u64>,
    pub kind: PlanNodeKind,
    pub relation: String,
    pub cost_total: f64,
    pub actual_ms: f64,
    pub rows_est: u64,
    pub rows_actual: u64,
    pub filter: Option<String>,
}

impl PlanNode {
    /// Ratio of actual rows to estimated rows (values `> 5.0` or `< 0.2` indicate planner skew).
    #[must_use]
    pub fn estimate_skew_ratio(&self) -> f64 {
        let est = self.rows_est.max(1) as f64;
        self.rows_actual as f64 / est
    }
}

/// Stateful `EXPLAIN ANALYZE` query plan model.
#[derive(Debug, Clone)]
pub struct QueryPlanState {
    pub sql: String,
    pub nodes: Vec<PlanNode>,
    pub selected_node: Option<u64>,
}

impl QueryPlanState {
    #[must_use]
    pub fn new(sql: impl Into<String>, nodes: Vec<PlanNode>) -> Self {
        let first = nodes.first().map(|n| n.id);
        Self { sql: sql.into(), nodes, selected_node: first }
    }

    #[must_use]
    pub fn total_ms(&self) -> f64 {
        self.nodes.iter().map(|n| n.actual_ms).fold(0.0_f64, f64::max).max(0.01)
    }

    /// Returns the ID of the leaf/operator node with the highest `actual_ms`.
    #[must_use]
    pub fn bottleneck_node_id(&self) -> Option<u64> {
        let has_children = |id: u64| self.nodes.iter().any(|n| n.parent_id == Some(id));
        self.nodes
            .iter()
            .filter(|n| !has_children(n.id))
            .max_by(|a, b| a.actual_ms.total_cmp(&b.actual_ms))
            .or_else(|| self.nodes.iter().max_by(|a, b| a.actual_ms.total_cmp(&b.actual_ms)))
            .map(|n| n.id)
    }

    #[must_use]
    pub fn node_depth(&self, id: u64) -> usize {
        let mut depth = 0;
        let mut cur = self.nodes.iter().find(|n| n.id == id).and_then(|n| n.parent_id);
        while let Some(pid) = cur {
            depth += 1;
            if depth > 16 {
                break;
            }
            cur = self.nodes.iter().find(|n| n.id == pid).and_then(|n| n.parent_id);
        }
        depth
    }
}

/// Renders the `EXPLAIN ANALYZE` execution tree with bottleneck and planner-skew highlights.
#[must_use]
pub fn query_plan_view(plan: &QueryPlanState, theme: &ThemeTokens) -> impl View {
    let bottleneck = plan.bottleneck_node_id();
    let total = plan.total_ms();
    let mut col = vstack(5.0)
        .push(Text::new(format!("EXPLAIN ANALYZE — {:.2} ms", total)).font_size(13.0))
        .push(
            container(Text::new(&plan.sql).font_size(10.5))
                .pad(6.0)
                .rounded(5.0)
                .background(theme.background),
        );

    for node in &plan.nodes {
        let depth = plan.node_depth(node.id);
        let pad_prefix = "  ".repeat(depth);
        let is_hot = bottleneck == Some(node.id);
        let skew = node.estimate_skew_ratio();
        let skew_warn = if !(0.2..=5.0).contains(&skew) {
            format!("  [SKEW {skew:.1}x]")
        } else {
            String::new()
        };
        let bg = if is_hot {
            Color::rgba(0.54, 0.18, 0.22, 0.65)
        } else if node.kind == PlanNodeKind::SeqScan {
            Color::rgba(0.46, 0.34, 0.12, 0.55)
        } else {
            theme.background
        };
        let rel = if node.relation.is_empty() {
            String::new()
        } else {
            format!(" on {}", node.relation)
        };
        let line = format!(
            "{pad_prefix}▸ {}{}  —  {:.2}ms  (rows: {} / est {}, cost {:.1}){skew_warn}",
            node.kind.label(),
            rel,
            node.actual_ms,
            node.rows_actual,
            node.rows_est,
            node.cost_total
        );
        col = col.push(container(Text::new(line).font_size(11.0)).pad(5.0).rounded(5.0).background(bg));
    }

    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
