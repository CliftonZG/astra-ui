//! LSP & Developer Workflow Overlays:
//! - Autocomplete popup with fuzzy filtering & symbol-kind badges
//! - Hover Documentation & Signature Help card
//! - Problems Panel & Workspace Search-in-Files panel

use super::code_editor::{DiagnosticSeverity, InlineDiagnostic};
use crate::ui::{button, container, divider, hstack, text, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    Function,
    Struct,
    Enum,
    Field,
    Variable,
    Keyword,
    Snippet,
    Module,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub detail: String,
    pub kind: CompletionKind,
    pub insert_text: String,
}

/// Filters completion items by case-insensitive subsequence/substring match.
#[must_use]
pub fn filter_completions(items: &[CompletionItem], query: &str) -> Vec<CompletionItem> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return items.to_vec();
    }
    items
        .iter()
        .filter(|it| it.label.to_ascii_lowercase().contains(&q))
        .cloned()
        .collect()
}

/// Renders an LSP Autocomplete popup anchored to the active cursor.
#[must_use]
pub fn lsp_completion_popup_view(
    items: &[CompletionItem],
    selected_index: usize,
    theme: &ThemeTokens,
) -> ViewNode {
    let mut col = vstack(3.0).push(text("Completions").font_size(10.5));
    for (i, item) in items.iter().take(8).enumerate() {
        let tag = match item.kind {
            CompletionKind::Function => "fn",
            CompletionKind::Struct => "st",
            CompletionKind::Enum => "en",
            CompletionKind::Field => "fd",
            CompletionKind::Variable => "vr",
            CompletionKind::Keyword => "kw",
            CompletionKind::Snippet => "sn",
            CompletionKind::Module => "md",
        };
        let bg = if i == selected_index {
            Color::rgba(theme.accent.r, theme.accent.g, theme.accent.b, 0.22)
        } else {
            Color::rgba(0.0, 0.0, 0.0, 0.0)
        };
        let row = hstack(8.0)
            .push(text(format!("[{tag}]")).font_size(10.5))
            .push(text(&item.label).font_size(12.0))
            .push(text(&item.detail).font_size(10.5));
        col = col.push(container(row).pad(4.0).rounded(5.0).background(bg));
    }
    let mut next_id = 1u64;
    container(col)
        .pad(8.0)
        .rounded(8.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

/// Renders an LSP Hover Documentation & Signature Help card.
#[must_use]
pub fn lsp_hover_card_view(
    signature: &str,
    docs: &str,
    quick_fixes: &[String],
    theme: &ThemeTokens,
) -> ViewNode {
    let mut col = vstack(6.0)
        .push(
            container(text(signature).font_size(12.0))
                .pad(6.0)
                .rounded(6.0)
                .background(theme.background),
        )
        .push(text(docs).font_size(11.5));

    if !quick_fixes.is_empty() {
        let mut actions = hstack(6.0);
        for fix in quick_fixes {
            actions = actions.push(button(fix).style(ButtonStyle::Ghost));
        }
        col = col.push(divider()).push(actions);
    }

    let mut next_id = 1u64;
    container(col)
        .pad(10.0)
        .rounded(8.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

/// Renders the IDE Problems Panel listing diagnostics across files.
#[must_use]
pub fn problems_panel_view(
    file_diagnostics: &[(String, InlineDiagnostic)],
    theme: &ThemeTokens,
) -> ViewNode {
    let mut col = vstack(4.0)
        .push(text(format!("Problems ({})", file_diagnostics.len())).font_size(12.5))
        .push(divider());

    for (file, d) in file_diagnostics {
        let badge = match d.severity {
            DiagnosticSeverity::Error => "[ERR]",
            DiagnosticSeverity::Warning => "[WRN]",
            DiagnosticSeverity::Info => "[INF]",
            DiagnosticSeverity::Hint => "[HNT]",
        };
        let row = hstack(8.0)
            .push(text(badge).font_size(11.0))
            .push(text(format!("{file}:{}", d.line + 1)).font_size(11.0))
            .push(text(&d.message).font_size(11.5));
        col = col.push(container(row).pad(4.0).rounded(5.0).background(theme.background));
    }

    let mut next_id = 1u64;
    container(col)
        .pad(10.0)
        .rounded(10.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

/// Single workspace search match shown in the Search-in-Files panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSearchHit {
    pub file: String,
    pub line: usize,
    pub preview: String,
}

/// Renders the IDE Workspace Search-in-Files panel with Regex/Case toggles.
#[must_use]
pub fn workspace_search_panel_view(
    query: &str,
    regex_mode: bool,
    case_sensitive: bool,
    hits: &[WorkspaceSearchHit],
    theme: &ThemeTokens,
) -> ViewNode {
    let header = hstack(6.0)
        .push(text(format!("Search: \"{query}\" ({} hits)", hits.len())).font_size(12.0))
        .push(button("Aa").style(if case_sensitive { ButtonStyle::Primary } else { ButtonStyle::Ghost }))
        .push(button(".*").style(if regex_mode { ButtonStyle::Primary } else { ButtonStyle::Ghost }));

    let mut col = vstack(5.0).push(header).push(divider());
    for hit in hits {
        let row = hstack(8.0)
            .push(text(format!("{}:{}", hit.file, hit.line + 1)).font_size(11.0))
            .push(text(&hit.preview).font_size(11.5));
        col = col.push(container(row).pad(4.0).rounded(5.0).background(theme.background));
    }
    let mut next_id = 1u64;
    container(col)
        .pad(10.0)
        .rounded(10.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lsp_completion_hover_problems_and_workspace_search_render() {
        let theme = ThemeTokens::dark();
        let items = vec![
            CompletionItem { label: "paint_minimap".into(), detail: "fn(&mut DrawCtx)".into(), kind: CompletionKind::Function, insert_text: "paint_minimap(".into() },
            CompletionItem { label: "ParticleSystem".into(), detail: "struct".into(), kind: CompletionKind::Struct, insert_text: "ParticleSystem".into() },
        ];
        let filtered = filter_completions(&items, "mini");
        assert_eq!(filtered.len(), 1);
        let _c = lsp_completion_popup_view(&filtered, 0, &theme);
        let _h = lsp_hover_card_view("pub fn paint_minimap(...)", "Draws scaled code bars.", &["Add import".into()], &theme);

        let diag = InlineDiagnostic {
            line: 12,
            col_start: 4,
            col_end: 10,
            severity: DiagnosticSeverity::Error,
            message: "expected `;`".into(),
            code: None,
        };
        let _p = problems_panel_view(&[("src/lib.rs".into(), diag)], &theme);
        let _s = workspace_search_panel_view(
            "DrawCtx",
            false,
            true,
            &[WorkspaceSearchHit { file: "src/draw_ctx.rs".into(), line: 118, preview: "pub struct DrawCtx<'a>".into() }],
            &theme,
        );
    }
}
