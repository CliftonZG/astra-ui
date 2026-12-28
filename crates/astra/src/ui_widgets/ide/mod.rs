//! IDE & Code Editor GUI suite for VS Code, Zed, and JetBrains-class applications.

pub mod code_editor;
pub mod debugger_git;
pub mod lsp_overlays;

pub use code_editor::{
    ide_code_editor_view, paint_code_minimap, DiagnosticSeverity, EditorCursor, GutterDiffKind,
    IdeCodeEditor, InlineDiagnostic,
};
pub use debugger_git::{
    debugger_panel_view, git_source_control_view, merge_conflict_banner_view, DebugVariable,
    DebuggerState, GitChangeEntry, GitFileStatus, StackFrameItem,
};
pub use lsp_overlays::{
    filter_completions, lsp_completion_popup_view, lsp_hover_card_view, problems_panel_view,
    workspace_search_panel_view, CompletionItem, CompletionKind, WorkspaceSearchHit,
};
