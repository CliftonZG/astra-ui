//! VS Code / Zed / JetBrains-class Code Editor GUI:
//! - Line-number gutter with breakpoint dots, git diff markers, and fold chevrons
//! - Multi-cursor carets, inline diagnostic squiggles, and AI ghost-text completion
//! - Sticky-scroll scope header, symbol breadcrumbs, and canvas Minimap painter

use crate::ui::{button, container, divider, hstack, text, vstack};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};
use std::collections::BTreeSet;

/// Severity of an inline LSP diagnostic squiggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Info,
    Hint,
}

/// Inline diagnostic attached to a line and column range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineDiagnostic {
    pub line: usize,
    pub col_start: usize,
    pub col_end: usize,
    pub severity: DiagnosticSeverity,
    pub message: String,
    pub code: Option<String>,
}

/// Git gutter change marker for a single line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GutterDiffKind {
    Added,
    Modified,
    Deleted,
}

/// Single caret inside a multi-cursor editor session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorCursor {
    pub line: usize,
    pub col: usize,
}

/// Stateful VS Code / Zed-style code editor GUI model.
#[derive(Debug, Clone)]
pub struct IdeCodeEditor {
    pub file_path: String,
    pub language: String,
    pub breadcrumbs: Vec<String>,
    pub sticky_scopes: Vec<String>,
    pub lines: Vec<String>,
    pub cursors: Vec<EditorCursor>,
    pub breakpoints: BTreeSet<usize>,
    pub folded_lines: BTreeSet<usize>,
    pub gutter_diffs: Vec<(usize, GutterDiffKind)>,
    pub diagnostics: Vec<InlineDiagnostic>,
    /// Inline AI ghost-text suggestion at the primary cursor `(line, suggestion)`.
    pub ghost_completion: Option<(usize, String)>,
}

impl IdeCodeEditor {
    #[must_use]
    pub fn new(file_path: impl Into<String>, language: impl Into<String>, source: &str) -> Self {
        Self {
            file_path: file_path.into(),
            language: language.into(),
            breadcrumbs: Vec::new(),
            sticky_scopes: Vec::new(),
            lines: source.lines().map(ToString::to_string).collect(),
            cursors: vec![EditorCursor { line: 0, col: 0 }],
            breakpoints: BTreeSet::new(),
            folded_lines: BTreeSet::new(),
            gutter_diffs: Vec::new(),
            diagnostics: Vec::new(),
            ghost_completion: None,
        }
    }

    pub fn toggle_breakpoint(&mut self, line: usize) -> bool {
        if !self.breakpoints.remove(&line) {
            self.breakpoints.insert(line);
            true
        } else {
            false
        }
    }

    /// Accepts the active AI ghost-text completion (Tab key) into the buffer.
    pub fn accept_ghost_completion(&mut self) -> bool {
        let Some((line, suggestion)) = self.ghost_completion.take() else {
            return false;
        };
        if let Some(buf) = self.lines.get_mut(line) {
            buf.push_str(&suggestion);
            return true;
        }
        false
    }
}

/// Renders the full IDE code editor view (breadcrumbs, sticky scroll, gutter, ghost text, status bar).
#[must_use]
pub fn ide_code_editor_view(editor: &IdeCodeEditor, theme: &ThemeTokens) -> ViewNode {
    let mut root = vstack(6.0);

    // 1. Breadcrumb symbol path
    let mut crumbs = hstack(6.0).push(text(&editor.file_path).font_size(11.5));
    for sym in &editor.breadcrumbs {
        crumbs = crumbs
            .push(text("›").font_size(11.0))
            .push(text(sym).font_size(11.5));
    }
    root = root.push(crumbs).push(divider());

    // 2. Sticky-scroll enclosing scopes
    if !editor.sticky_scopes.is_empty() {
        let mut sticky = vstack(2.0);
        for scope in &editor.sticky_scopes {
            sticky = sticky.push(text(scope).font_size(11.5));
        }
        root = root.push(
            container(sticky)
                .pad(6.0)
                .rounded(6.0)
                .background(theme.surface),
        );
    }

    // 3. Code lines + gutter (breakpoints, git diff bar, line numbers, ghost text, diagnostics)
    let mut body = vstack(2.0);
    for (idx, line) in editor.lines.iter().enumerate() {
        let bp = if editor.breakpoints.contains(&idx) { "●" } else { " " };
        let diff = editor
            .gutter_diffs
            .iter()
            .find(|(l, _)| *l == idx)
            .map_or(" ", |(_, k)| match k {
                GutterDiffKind::Added => "+",
                GutterDiffKind::Modified => "~",
                GutterDiffKind::Deleted => "-",
            });
        let fold = if editor.folded_lines.contains(&idx) { "▸" } else { " " };
        let has_err = editor
            .diagnostics
            .iter()
            .any(|d| d.line == idx && d.severity == DiagnosticSeverity::Error);
        let row_bg = if has_err {
            Color::rgba(0.92, 0.28, 0.30, 0.14)
        } else {
            Color::rgba(0.0, 0.0, 0.0, 0.0)
        };

        let mut row = hstack(4.0)
            .push(text(format!("{bp}{diff}{fold}{:>3}", idx + 1)).font_size(11.0))
            .push(text(line).font_size(12.0));

        if let Some((gl, ghost)) = &editor.ghost_completion {
            if *gl == idx {
                row = row.push(text(format!(" {ghost} [Tab]")).font_size(11.5));
            }
        }
        body = body.push(container(row).pad(2.0).background(row_bg));
    }
    root = root.push(body);

    // 4. Status bar
    let primary = editor.cursors.first().copied().unwrap_or(EditorCursor { line: 0, col: 0 });
    let err_count = editor
        .diagnostics
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Error)
        .count();
    let warn_count = editor
        .diagnostics
        .iter()
        .filter(|d| d.severity == DiagnosticSeverity::Warning)
        .count();
    let status = hstack(12.0)
        .push(text(format!("Ln {}, Col {}", primary.line + 1, primary.col + 1)).font_size(11.0))
        .push(text(format!("{} cursors", editor.cursors.len())).font_size(11.0))
        .push(text(format!("E:{err_count} W:{warn_count}")).font_size(11.0))
        .push(text(&editor.language).font_size(11.0))
        .push(button("Format").style(ButtonStyle::Ghost));
    root = root.push(divider()).push(status);

    let mut next_id = 1u64;
    container(root)
        .pad(10.0)
        .rounded(10.0)
        .background(theme.background)
        .into_node(&mut next_id)
}

/// Paints a VS Code / Sublime-style code Minimap with viewport lens and diagnostic ticks.
pub fn paint_code_minimap(
    ctx: &mut DrawCtx<'_>,
    editor: &IdeCodeEditor,
    visible_start_line: usize,
    visible_line_count: usize,
    theme: &ThemeTokens,
) {
    ctx.clear(theme.surface, 6.0);
    let total = editor.lines.len().max(1) as f32;
    let line_h = (ctx.rect.height / total).clamp(1.5, 4.0);

    // Viewport lens box
    let vy = (visible_start_line as f32) * line_h;
    let vh = (visible_line_count as f32) * line_h;
    ctx.rounded_rect(
        0.0,
        vy,
        ctx.rect.width,
        vh.min(ctx.rect.height - vy).max(8.0),
        3.0,
        Color::rgba(theme.accent.r, theme.accent.g, theme.accent.b, 0.22),
    );

    // Scaled token bars
    for (i, line) in editor.lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent = (line.len() - line.trim_start().len()) as f32 * 1.2;
        let w = (trimmed.len() as f32 * 1.4).min((ctx.rect.width - indent - 6.0).max(4.0));
        ctx.rounded_rect(
            4.0 + indent.min(24.0),
            (i as f32) * line_h,
            w,
            (line_h - 0.6).max(1.0),
            0.5,
            Color::rgba(theme.foreground.r, theme.foreground.g, theme.foreground.b, 0.35),
        );
    }

    // Error/warning ticks on the right edge
    for d in &editor.diagnostics {
        let col = match d.severity {
            DiagnosticSeverity::Error => Color::rgba(0.96, 0.26, 0.30, 1.0),
            DiagnosticSeverity::Warning => Color::rgba(0.98, 0.78, 0.22, 1.0),
            _ => theme.accent,
        };
        ctx.rounded_rect(ctx.rect.width - 5.0, (d.line as f32) * line_h, 4.0, 3.0, 1.0, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{DisplayList, Rect};

    #[test]
    fn ide_code_editor_breakpoints_ghost_completion_and_minimap() {
        let mut ed = IdeCodeEditor::new("src/main.rs", "Rust", "fn main() {\n    let x = 1;\n}");
        ed.breadcrumbs = vec!["src".into(), "main.rs".into(), "fn main".into()];
        ed.sticky_scopes = vec!["fn main() {".into()];
        ed.gutter_diffs.push((1, GutterDiffKind::Added));
        ed.diagnostics.push(InlineDiagnostic {
            line: 1,
            col_start: 8,
            col_end: 9,
            severity: DiagnosticSeverity::Warning,
            message: "unused variable `x`".into(),
            code: Some("unused_variables".into()),
        });
        assert!(ed.toggle_breakpoint(1));
        ed.ghost_completion = Some((1, " // init".into()));
        assert!(ed.accept_ghost_completion());
        assert!(ed.lines[1].ends_with("// init"));

        let theme = ThemeTokens::dark();
        let _v = ide_code_editor_view(&ed, &theme);

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 90.0, 220.0), &mut dl, None);
            paint_code_minimap(&mut ctx, &ed, 0, 2, &theme);
        }
        assert!(!dl.is_empty());
    }
}
