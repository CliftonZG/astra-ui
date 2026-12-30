//! Agentic GUI primitives for Hermes, Claude Code, Gemini Agent, and ChatGPT
//! Operator-style workflows:
//! - Tool-call timeline cards & parallel subagent swimlanes
//! - Human-in-the-loop Confirmation / Permission cards (`Approve` / `Always` / `Deny`)
//! - Inline code diff hunks & terminal output cards

use crate::ui::{button, container, divider, hstack, text, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};

/// Live execution state of an agent tool invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCallStatus {
    Queued,
    Running,
    AwaitingApproval,
    Succeeded,
    Failed,
}

/// Visual card representing one tool call inside an agent turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCallCard {
    pub id: String,
    pub tool_name: String,
    pub summary: String,
    pub arguments_json: String,
    pub output_preview: String,
    pub status: ToolCallStatus,
    pub duration_ms: u32,
    pub expanded: bool,
}

/// Parallel subagent status lane (Hermes / Gemini / Claude multi-agent orchestration).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubagentLane {
    pub role: String,
    pub task_summary: String,
    pub status: ToolCallStatus,
    pub tool_calls_completed: usize,
}

/// Risk level displayed on a human-in-the-loop approval card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskLevel {
    Low,
    Elevated,
    Destructive,
}

/// User decision on an [`ApprovalRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalDecision {
    Pending,
    ApprovedOnce,
    ApprovedAlways,
    Denied,
}

/// Human-in-the-loop permission prompt for external or shell actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRequest {
    pub action_title: String,
    pub target: String,
    pub side_effect: String,
    pub risk: RiskLevel,
    pub decision: ApprovalDecision,
}

/// Single line inside an inline code diff preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub content: String,
}

/// Inline code diff card with Accept/Reject controls (Hermes / Claude / ChatGPT Canvas).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineDiffCard {
    pub file_path: String,
    pub lines: Vec<DiffLine>,
    pub accepted: Option<bool>,
}

/// Terminal command + exit-code output card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalOutputCard {
    pub command: String,
    pub cwd: String,
    pub exit_code: Option<i32>,
    pub output: String,
}

/// Renders a single collapsible agent tool-call card.
#[must_use]
pub fn tool_call_card_view(card: &ToolCallCard, theme: &ThemeTokens) -> ViewNode {
    let badge = match card.status {
        ToolCallStatus::Queued => "[...]",
        ToolCallStatus::Running => "[RUN]",
        ToolCallStatus::AwaitingApproval => "[ASK]",
        ToolCallStatus::Succeeded => "[OK]",
        ToolCallStatus::Failed => "[ERR]",
    };
    let mut col = vstack(6.0).push(
        hstack(8.0)
            .push(text(badge).font_size(11.0))
            .push(text(&card.tool_name).font_size(12.5))
            .push(text(&card.summary).font_size(12.0))
            .push(text(format!("{}ms", card.duration_ms)).font_size(10.5)),
    );
    if card.expanded {
        col = col
            .push(divider())
            .push(text(format!("Args: {}", card.arguments_json)).font_size(11.0))
            .push(text(format!("Out: {}", card.output_preview)).font_size(11.0));
    }
    let mut next_id = 1u64;
    container(col)
        .pad(8.0)
        .rounded(8.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

/// Renders parallel subagent execution lanes.
#[must_use]
pub fn subagent_lanes_view(lanes: &[SubagentLane], theme: &ThemeTokens) -> ViewNode {
    let mut col = vstack(6.0).push(text(format!("Active Subagents ({})", lanes.len())).font_size(12.0));
    for lane in lanes {
        let row = hstack(8.0)
            .push(text(&lane.role).font_size(12.0))
            .push(text(&lane.task_summary).font_size(11.5))
            .push(text(format!("{} tools", lane.tool_calls_completed)).font_size(10.5));
        col = col.push(container(row).pad(6.0).rounded(6.0).background(theme.surface));
    }
    let mut next_id = 1u64;
    col.into_node(&mut next_id)
}

/// Renders a human-in-the-loop confirmation/permission card.
#[must_use]
pub fn approval_card_view(req: &ApprovalRequest, _theme: &ThemeTokens) -> ViewNode {
    let tint = match req.risk {
        RiskLevel::Low => Color::rgba(0.20, 0.55, 0.95, 0.14),
        RiskLevel::Elevated => Color::rgba(0.95, 0.68, 0.18, 0.16),
        RiskLevel::Destructive => Color::rgba(0.92, 0.28, 0.30, 0.18),
    };
    let status_text = match req.decision {
        ApprovalDecision::Pending => "Awaiting your confirmation",
        ApprovalDecision::ApprovedOnce => "Approved",
        ApprovalDecision::ApprovedAlways => "Approved for session",
        ApprovalDecision::Denied => "Denied",
    };
    let mut col = vstack(6.0)
        .push(text(&req.action_title).font_size(14.0))
        .push(text(format!("Target: {}", req.target)).font_size(12.0))
        .push(text(&req.side_effect).font_size(11.5))
        .push(text(status_text).font_size(11.0));

    if req.decision == ApprovalDecision::Pending {
        col = col.push(
            hstack(8.0)
                .push(
                    button("Approve")
                        .style(ButtonStyle::Primary)
                        .on_click_id(format!("ai_chat:approve:{}", req.target)),
                )
                .push(
                    button("Always Allow")
                        .style(ButtonStyle::Secondary)
                        .on_click_id(format!("ai_chat:approve_always:{}", req.target)),
                )
                .push(
                    button("Deny")
                        .style(ButtonStyle::Destructive)
                        .on_click_id(format!("ai_chat:deny:{}", req.target)),
                ),
        );
    }

    let mut next_id = 1u64;
    container(col)
        .pad(12.0)
        .rounded(10.0)
        .background(tint)
        .into_node(&mut next_id)
}

/// Renders a unified inline diff card with Accept/Reject buttons.
#[must_use]
pub fn inline_diff_card_view(diff: &InlineDiffCard, theme: &ThemeTokens) -> ViewNode {
    let mut col = vstack(4.0).push(
        hstack(8.0)
            .push(text(&diff.file_path).font_size(12.5))
            .push(
                button("Accept")
                    .style(ButtonStyle::Primary)
                    .on_click_id(format!("ai_chat:diff_accept:{}", diff.file_path)),
            )
            .push(
                button("Reject")
                    .style(ButtonStyle::Ghost)
                    .on_click_id(format!("ai_chat:diff_reject:{}", diff.file_path)),
            ),
    );
    for line in &diff.lines {
        let (prefix, bg) = match line.kind {
            DiffLineKind::Added => ("+ ", Color::rgba(0.18, 0.72, 0.42, 0.18)),
            DiffLineKind::Removed => ("- ", Color::rgba(0.90, 0.28, 0.30, 0.18)),
            DiffLineKind::Context => ("  ", Color::rgba(0.0, 0.0, 0.0, 0.0)),
        };
        col = col.push(
            container(text(format!("{prefix}{}", line.content)).font_size(11.5))
                .pad(2.0)
                .background(bg),
        );
    }
    let mut next_id = 1u64;
    container(col)
        .pad(10.0)
        .rounded(8.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

/// Renders an agent shell/terminal command output card.
#[must_use]
pub fn terminal_output_card_view(term: &TerminalOutputCard, theme: &ThemeTokens) -> ViewNode {
    let code_label = match term.exit_code {
        Some(0) => "exit 0".into(),
        Some(c) => format!("exit {c}"),
        None => "running...".into(),
    };
    let mut next_id = 1u64;
    container(
        vstack(6.0)
            .push(
                hstack(8.0)
                    .push(text(format!("$ {}", term.command)).font_size(12.5))
                    .push(text(code_label).font_size(11.0)),
            )
            .push(divider())
            .push(text(&term.output).font_size(11.5)),
    )
    .pad(10.0)
    .rounded(8.0)
    .background(theme.surface)
    .into_node(&mut next_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_tool_subagent_approval_diff_and_terminal_cards_render() {
        let theme = ThemeTokens::dark();
        let card = ToolCallCard {
            id: "tc_1".into(),
            tool_name: "execute_bash".into(),
            summary: "Run cargo test".into(),
            arguments_json: "{\"cmd\":\"cargo test\"}".into(),
            output_preview: "274 passed".into(),
            status: ToolCallStatus::Succeeded,
            duration_ms: 1420,
            expanded: true,
        };
        let _tc = tool_call_card_view(&card, &theme);

        let lane = SubagentLane {
            role: "Codebase Researcher".into(),
            task_summary: "Audit render pipeline".into(),
            status: ToolCallStatus::Running,
            tool_calls_completed: 3,
        };
        let _sl = subagent_lanes_view(&[lane], &theme);

        let req = ApprovalRequest {
            action_title: "Delete temporary build cache".into(),
            target: "target/tmp".into(),
            side_effect: "Removes 120 MB of build artifacts".into(),
            risk: RiskLevel::Elevated,
            decision: ApprovalDecision::Pending,
        };
        let _ap = approval_card_view(&req, &theme);

        let diff = InlineDiffCard {
            file_path: "src/main.rs".into(),
            lines: vec![
                DiffLine { kind: DiffLineKind::Removed, content: "let x = 1;".into() },
                DiffLine { kind: DiffLineKind::Added, content: "let x = 2;".into() },
            ],
            accepted: None,
        };
        let _df = inline_diff_card_view(&diff, &theme);

        let term = TerminalOutputCard {
            command: "cargo test --lib".into(),
            cwd: "astra-ui".into(),
            exit_code: Some(0),
            output: "test result: ok.".into(),
        };
        let _tm = terminal_output_card_view(&term, &theme);
    }
}
