//! Split-screen Artifacts / Canvas side panel (Claude Artifacts, ChatGPT Canvas,
//! Gemini Canvas) with version history, Preview/Code/Diff tabs, inline Canvas
//! comments, and responsive split-shell composition.

use crate::ui::{button, container, divider, hstack, text, vstack};
use astra_style_layout::ThemeTokens;
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};

/// Category of live artifact rendered in the side panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArtifactKind {
    HtmlWebApp,
    ReactComponent,
    MarkdownDoc,
    CodeFile { language: String },
    SvgGraphic,
    MermaidDiagram,
    SpreadsheetPreview,
}

/// Active tab inside the Artifact / Canvas header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArtifactTab {
    #[default]
    Preview,
    Code,
    Diff,
}

/// Single immutable snapshot inside an artifact's version history (`v1`, `v2`, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactVersion {
    pub version: u32,
    pub label: String,
    pub content: String,
}

/// Inline review comment pinned to a line range in Canvas mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasComment {
    pub line_start: usize,
    pub line_end: usize,
    pub author: String,
    pub note: String,
    pub resolved: bool,
}

/// Stateful Artifact / Canvas document with version switching and inline comments.
#[derive(Debug, Clone)]
pub struct ArtifactDoc {
    pub id: String,
    pub title: String,
    pub kind: ArtifactKind,
    pub versions: Vec<ArtifactVersion>,
    pub active_version_index: usize,
    pub active_tab: ArtifactTab,
    pub comments: Vec<CanvasComment>,
    pub fullscreen: bool,
}

impl ArtifactDoc {
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        kind: ArtifactKind,
        initial_content: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            kind,
            versions: vec![ArtifactVersion {
                version: 1,
                label: "v1".into(),
                content: initial_content.into(),
            }],
            active_version_index: 0,
            active_tab: ArtifactTab::Preview,
            comments: Vec::new(),
            fullscreen: false,
        }
    }

    pub fn push_version(&mut self, content: impl Into<String>) -> u32 {
        let next = (self.versions.len() as u32) + 1;
        self.versions.push(ArtifactVersion {
            version: next,
            label: format!("v{next}"),
            content: content.into(),
        });
        self.active_version_index = self.versions.len() - 1;
        next
    }

    pub fn select_version(&mut self, index: usize) -> bool {
        if index < self.versions.len() {
            self.active_version_index = index;
            return true;
        }
        false
    }

    #[must_use]
    pub fn current_content(&self) -> &str {
        self.versions
            .get(self.active_version_index)
            .map_or("", |v| v.content.as_str())
    }

    pub fn add_comment(
        &mut self,
        line_start: usize,
        line_end: usize,
        author: impl Into<String>,
        note: impl Into<String>,
    ) {
        self.comments.push(CanvasComment {
            line_start,
            line_end,
            author: author.into(),
            note: note.into(),
            resolved: false,
        });
    }
}

/// Renders the Claude Artifacts / ChatGPT Canvas / Gemini Canvas side panel.
#[must_use]
pub fn artifact_panel_view(doc: &ArtifactDoc, theme: &ThemeTokens) -> ViewNode {
    let ver_label = doc
        .versions
        .get(doc.active_version_index)
        .map_or("v1", |v| v.label.as_str());

    let header = hstack(8.0)
        .push(text(&doc.title).font_size(15.0))
        .push(
            container(text(ver_label).font_size(11.0))
                .pad(4.0)
                .rounded(6.0)
                .background(theme.background),
        )
        .push(
            button("Preview").style(if doc.active_tab == ArtifactTab::Preview {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Ghost
            }),
        )
        .push(
            button("Code").style(if doc.active_tab == ArtifactTab::Code {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Ghost
            }),
        )
        .push(
            button("Diff").style(if doc.active_tab == ArtifactTab::Diff {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Ghost
            }),
        )
        .push(button("Copy").style(ButtonStyle::Ghost))
        .push(button("Download").style(ButtonStyle::Ghost));

    let body_text = match doc.active_tab {
        ArtifactTab::Preview => format!("[Live Preview] {}", doc.current_content()),
        ArtifactTab::Code => doc.current_content().to_string(),
        ArtifactTab::Diff => {
            if doc.active_version_index > 0 {
                let prev = &doc.versions[doc.active_version_index - 1].content;
                format!("--- prev ({} chars)\n+++ curr ({} chars)", prev.len(), doc.current_content().len())
            } else {
                "Initial version (no prior diff)".into()
            }
        }
    };

    let mut col = vstack(10.0)
        .push(header)
        .push(divider())
        .push(
            container(text(body_text).font_size(12.5))
                .pad(12.0)
                .rounded(8.0)
                .background(theme.background),
        );

    let open_comments: Vec<&CanvasComment> =
        doc.comments.iter().filter(|c| !c.resolved).collect();
    if !open_comments.is_empty() {
        col = col.push(divider()).push(
            text(format!("Canvas Comments ({})", open_comments.len())).font_size(12.0),
        );
        for c in open_comments {
            col = col.push(
                container(
                    text(format!("L{}-L{} {}: {}", c.line_start, c.line_end, c.author, c.note))
                        .font_size(11.5),
                )
                .pad(6.0)
                .rounded(6.0)
                .background(theme.background),
            );
        }
    }

    let mut next_id = 1u64;
    container(col)
        .pad(12.0)
        .rounded(12.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

/// Composes a split-screen Chat + Artifact/Canvas workspace shell.
#[must_use]
pub fn chat_with_artifact_shell(
    chat_pane: ViewNode,
    artifact: Option<&ArtifactDoc>,
    theme: &ThemeTokens,
) -> ViewNode {
    let mut next_id = 1u64;
    match artifact {
        Some(doc) if doc.fullscreen => artifact_panel_view(doc, theme),
        Some(doc) => hstack(12.0)
            .push(chat_pane)
            .push(artifact_panel_view(doc, theme))
            .into_node(&mut next_id),
        None => chat_pane,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_versions_tabs_comments_and_split_shell() {
        let mut doc = ArtifactDoc::new(
            "art_1",
            "Interactive Physics Sim",
            ArtifactKind::HtmlWebApp,
            "<div>v1</div>",
        );
        assert_eq!(doc.push_version("<div>v2 improved</div>"), 2);
        assert_eq!(doc.current_content(), "<div>v2 improved</div>");
        doc.add_comment(1, 3, "Clifton", "Increase damping slightly");
        doc.active_tab = ArtifactTab::Diff;

        let theme = ThemeTokens::dark();
        let panel = artifact_panel_view(&doc, &theme);
        let _shell = chat_with_artifact_shell(panel, Some(&doc), &theme);
        assert!(doc.select_version(0));
        assert_eq!(doc.current_content(), "<div>v1</div>");
    }
}
