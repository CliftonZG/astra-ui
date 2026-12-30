//! Integrated IDE Debugger & Git Source Control GUI:
//! - Debug Toolbar (Continue, Step Over, Step Into, Step Out, Restart, Stop),
//!   Call Stack frames, Watch & Variables inspector
//! - Git Source Control Panel (Branch pill, Staged/Modified/Untracked, Commit box)
//! - 3-Way Merge Conflict action bar (`Accept Current | Accept Incoming | Accept Both`)

use crate::ui::{button, container, divider, hstack, text, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};

/// Single frame in the debugger Call Stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackFrameItem {
    pub function: String,
    pub file: String,
    pub line: usize,
    pub active: bool,
}

/// Variable / Watch expression entry in the Debugger sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugVariable {
    pub name: String,
    pub value: String,
    pub type_name: String,
}

/// Live IDE Debugger state.
#[derive(Debug, Clone, Default)]
pub struct DebuggerState {
    pub running: bool,
    pub paused: bool,
    pub frames: Vec<StackFrameItem>,
    pub variables: Vec<DebugVariable>,
}

/// Renders the IDE Debugger toolbar, Call Stack, and Variables inspector.
#[must_use]
pub fn debugger_panel_view(state: &DebuggerState, theme: &ThemeTokens) -> ViewNode {
    let toolbar = hstack(6.0)
        .push(
            button(if state.paused { "Continue" } else { "Pause" })
                .style(ButtonStyle::Primary)
                .on_click_id(if state.paused {
                    "ide:debug:continue"
                } else {
                    "ide:debug:pause"
                }),
        )
        .push(
            button("Step Over")
                .style(ButtonStyle::Secondary)
                .on_click_id("ide:debug:step_over"),
        )
        .push(
            button("Step Into")
                .style(ButtonStyle::Secondary)
                .on_click_id("ide:debug:step_into"),
        )
        .push(
            button("Step Out")
                .style(ButtonStyle::Secondary)
                .on_click_id("ide:debug:step_out"),
        )
        .push(
            button("Restart")
                .style(ButtonStyle::Ghost)
                .on_click_id("ide:debug:restart"),
        )
        .push(
            button("Stop")
                .style(ButtonStyle::Destructive)
                .on_click_id("ide:debug:stop"),
        );

    let mut col = vstack(8.0)
        .push(text("Debugger").font_size(13.0))
        .push(toolbar)
        .push(divider())
        .push(text(format!("Call Stack ({})", state.frames.len())).font_size(11.5));

    for frame in &state.frames {
        let bg = if frame.active {
            Color::rgba(theme.accent.r, theme.accent.g, theme.accent.b, 0.20)
        } else {
            Color::rgba(0.0, 0.0, 0.0, 0.0)
        };
        col = col.push(
            container(
                text(format!("{} — {}:{}", frame.function, frame.file, frame.line)).font_size(11.5),
            )
            .pad(4.0)
            .rounded(5.0)
            .background(bg),
        );
    }

    col = col
        .push(divider())
        .push(text(format!("Variables ({})", state.variables.len())).font_size(11.5));
    for var in &state.variables {
        col = col.push(
            text(format!("{}: {} = {}", var.name, var.type_name, var.value)).font_size(11.5),
        );
    }

    let mut next_id = 1u64;
    container(col)
        .pad(10.0)
        .rounded(10.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

/// Git file status badge inside Source Control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitFileStatus {
    Modified,
    Added,
    Deleted,
    Untracked,
    Conflicted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitChangeEntry {
    pub path: String,
    pub status: GitFileStatus,
    pub staged: bool,
}

/// Renders the IDE Git Source Control sidebar panel.
#[must_use]
pub fn git_source_control_view(
    branch: &str,
    commit_message: &str,
    changes: &[GitChangeEntry],
    theme: &ThemeTokens,
) -> ViewNode {
    let staged_count = changes.iter().filter(|c| c.staged).count();
    let unstaged_count = changes.len() - staged_count;

    let mut col = vstack(8.0)
        .push(
            hstack(8.0)
                .push(text(format!("Source Control • ⎇ {branch}")).font_size(13.0))
                .push(button("Sync").style(ButtonStyle::Ghost).on_click_id("ide:git:sync")),
        )
        .push(
            container(
                text(if commit_message.is_empty() {
                    "Commit message (Ctrl+Enter to commit)"
                } else {
                    commit_message
                })
                .font_size(12.0),
            )
            .pad(8.0)
            .rounded(6.0)
            .background(theme.background),
        )
        .push(
            button(format!("Commit ({staged_count} staged)"))
                .style(ButtonStyle::Primary)
                .on_click_id("ide:git:commit"),
        )
        .push(divider())
        .push(text(format!("Changes ({unstaged_count} unstaged / {staged_count} staged)")).font_size(11.5));

    for entry in changes {
        let code = match entry.status {
            GitFileStatus::Modified => "M",
            GitFileStatus::Added => "A",
            GitFileStatus::Deleted => "D",
            GitFileStatus::Untracked => "U",
            GitFileStatus::Conflicted => "!",
        };
        let stage_tag = if entry.staged { "[staged]" } else { "" };
        col = col.push(
            container(
                text(format!("[{code}] {} {stage_tag}", entry.path)).font_size(11.5),
            )
            .pad(4.0)
            .rounded(5.0)
            .background(theme.background),
        );
    }

    let mut next_id = 1u64;
    container(col)
        .pad(10.0)
        .rounded(10.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

/// Renders an inline 3-way Git Merge Conflict action header (`Accept Current | Incoming | Both`).
#[must_use]
pub fn merge_conflict_banner_view(
    current_label: &str,
    incoming_label: &str,
    theme: &ThemeTokens,
) -> ViewNode {
    let mut next_id = 1u64;
    container(
        hstack(8.0)
            .push(text(format!("Conflict ({current_label} vs {incoming_label})")).font_size(11.5))
            .push(
                button("Accept Current")
                    .style(ButtonStyle::Primary)
                    .on_click_id("ide:merge:accept_current"),
            )
            .push(
                button("Accept Incoming")
                    .style(ButtonStyle::Secondary)
                    .on_click_id("ide:merge:accept_incoming"),
            )
            .push(
                button("Accept Both")
                    .style(ButtonStyle::Ghost)
                    .on_click_id("ide:merge:accept_both"),
            ),
    )
    .pad(6.0)
    .rounded(6.0)
    .background(Color::rgba(theme.accent.r, theme.accent.g, theme.accent.b, 0.16))
    .into_node(&mut next_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debugger_git_source_control_and_merge_conflict_render() {
        let theme = ThemeTokens::dark();
        let dbg = DebuggerState {
            running: true,
            paused: true,
            frames: vec![StackFrameItem { function: "step_physics".into(), file: "emitter.rs".into(), line: 205, active: true }],
            variables: vec![DebugVariable { name: "dt".into(), value: "0.016".into(), type_name: "f32".into() }],
        };
        let _d = debugger_panel_view(&dbg, &theme);

        let changes = vec![
            GitChangeEntry { path: "src/ide/code_editor.rs".into(), status: GitFileStatus::Added, staged: true },
            GitChangeEntry { path: "src/prelude.rs".into(), status: GitFileStatus::Modified, staged: false },
        ];
        let _g = git_source_control_view("main", "feat(ide): add debugger panel", &changes, &theme);
        let _m = merge_conflict_banner_view("HEAD", "feature/graph", &theme);
    }
}
