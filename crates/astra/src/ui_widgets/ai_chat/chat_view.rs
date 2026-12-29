//! Complete AI Chat App shell view combining Sidebar (Projects/Gems/Folders +
//! pinned/recent threads), Active Conversation Stream (branch switcher `< 2/3 >`,
//! streaming telemetry, custom OCP parts, feedback bar), and Multimodal Composer.

use super::thread::{
    ChatMessage, ComposerAttachment, ComposerState, ConversationTree, MessagePart,
    MessagePartRegistry, MessageRole, StreamPhase, ThinkingEffort,
};
use crate::ui::{button, container, divider, hstack, text, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};

/// Sidebar entry summarizing a saved conversation thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidebarChatEntry {
    pub id: String,
    pub title: String,
    pub folder: Option<String>,
    pub pinned: bool,
    pub active: bool,
}

/// Renders the left conversation sidebar (New Chat, Projects/Gems, Pinned & Recent).
#[must_use]
pub fn chat_sidebar_view(
    projects: &[String],
    chats: &[SidebarChatEntry],
    theme: &ThemeTokens,
) -> ViewNode {
    let mut col = vstack(8.0)
        .push(button("+ New Chat").style(ButtonStyle::Primary).on_click_id("ai_chat:new_chat"))
        .push(divider());

    if !projects.is_empty() {
        col = col.push(text("Projects & Gems").font_size(11.0));
        for proj in projects {
            col = col.push(
                container(text(format!("◆ {proj}")).font_size(12.0))
                    .pad(6.0)
                    .rounded(6.0)
                    .background(theme.background),
            );
        }
        col = col.push(divider());
    }

    col = col.push(text("Chats").font_size(11.0));
    for item in chats {
        let prefix = if item.pinned { "★ " } else { "" };
        let bg = if item.active {
            Color::rgba(theme.accent.r, theme.accent.g, theme.accent.b, 0.18)
        } else {
            Color::rgba(0.0, 0.0, 0.0, 0.0)
        };
        col = col.push(
            container(text(format!("{prefix}{}", item.title)).font_size(12.5))
                .pad(6.0)
                .rounded(6.0)
                .background(bg),
        );
    }

    let mut next_id = 1u64;
    container(col)
        .pad(10.0)
        .rounded(12.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

/// Renders the active branching conversation thread with version switchers & actions.
#[must_use]
pub fn chat_thread_view(
    tree: &ConversationTree,
    registry: &MessagePartRegistry,
    theme: &ThemeTokens,
) -> ViewNode {
    let mut col = vstack(12.0).push(text(&tree.title).font_size(18.0)).push(divider());

    for msg in tree.active_path() {
        col = col.push(render_message_bubble(tree, msg, registry, theme));
    }

    let mut next_id = 1u64;
    container(col)
        .pad(12.0)
        .rounded(12.0)
        .background(theme.background)
        .into_node(&mut next_id)
}

fn render_message_bubble(
    tree: &ConversationTree,
    msg: &ChatMessage,
    registry: &MessagePartRegistry,
    theme: &ThemeTokens,
) -> ViewNode {
    let mut next_id = 10_000u64.wrapping_add(msg.id.0.wrapping_mul(31));
    let role_label = match msg.role {
        MessageRole::User => "You".to_string(),
        MessageRole::Assistant => msg.model_label.clone().unwrap_or_else(|| "Assistant".into()),
        MessageRole::System => "System".to_string(),
        MessageRole::Tool => "Tool".to_string(),
    };

    let mut body = vstack(6.0).push(text(role_label).font_size(11.5));

    for part in &msg.parts {
        match part {
            MessagePart::Text(t) => body = body.push(text(t).font_size(13.5)),
            MessagePart::Code { language, code } => {
                body = body.push(
                    container(
                        vstack(4.0)
                            .push(text(language).font_size(10.5))
                            .push(text(code).font_size(12.0)),
                    )
                    .pad(8.0)
                    .rounded(8.0)
                    .background(theme.background),
                );
            }
            MessagePart::ArtifactRef { title, version, .. } => {
                body = body.push(
                    container(text(format!("◫ Open Artifact: {title} (v{version})")).font_size(12.0))
                        .pad(8.0)
                        .rounded(8.0)
                        .background(Color::rgba(theme.accent.r, theme.accent.g, theme.accent.b, 0.16)),
                );
            }
            MessagePart::CitationRef { index } => {
                body = body.push(text(format!("[{index}]")).font_size(11.0));
            }
            MessagePart::Custom { kind, payload } => {
                if let Some(custom) = registry.render_custom(kind, payload, theme) {
                    body = body.push(custom);
                } else {
                    body = body.push(text(format!("[{kind}] {payload}")).font_size(12.0));
                }
            }
        }
    }

    // Footer: sibling branch switcher (< 2/3 >), streaming telemetry, and feedback actions
    let mut footer = hstack(6.0);
    let (pos, total) = tree.sibling_position(msg.id);
    if total > 1 {
        footer = footer.push(text(format!("< {pos} / {total} >")).font_size(11.0));
    }
    match msg.stream {
        StreamPhase::Streaming { tokens_per_sec, ttft_ms } => {
            footer = footer
                .push(text(format!("{tokens_per_sec:.0} tok/s • TTFT {ttft_ms}ms")).font_size(10.5))
                .push(button("Stop").style(ButtonStyle::Destructive));
        }
        StreamPhase::Complete { total_tokens, elapsed_ms } if msg.role == MessageRole::Assistant => {
            footer = footer
                .push(text(format!("{total_tokens} tok • {:.1}s", elapsed_ms as f32 / 1000.0)).font_size(10.5))
                .push(button("Copy").style(ButtonStyle::Ghost))
                .push(button("Regenerate").style(ButtonStyle::Ghost))
                .push(button("Good").style(ButtonStyle::Ghost))
                .push(button("Listen").style(ButtonStyle::Ghost));
        }
        _ => {}
    }
    body = body.push(footer);

    let bg = if msg.role == MessageRole::User {
        Color::rgba(theme.accent.r, theme.accent.g, theme.accent.b, 0.14)
    } else {
        theme.surface
    };
    container(body)
        .pad(10.0)
        .rounded(10.0)
        .background(bg)
        .into_node(&mut next_id)
}

/// Renders the multimodal AI prompt composer (attachments, model/effort pills, toggles, Send/Voice).
#[must_use]
pub fn chat_composer_view(composer: &ComposerState, theme: &ThemeTokens) -> ViewNode {
    let mut col = vstack(8.0);

    if !composer.attachments.is_empty() {
        let mut tray = hstack(6.0);
        for att in &composer.attachments {
            let label = match att {
                ComposerAttachment::Image { name, width, height } => format!("Img: {name} ({width}x{height})"),
                ComposerAttachment::File { name, size_kb, .. } => format!("File: {name} ({size_kb}KB)"),
                ComposerAttachment::PastedSnippet { label, line_count } => format!("Paste: {label} ({line_count}L)"),
                ComposerAttachment::Connector { name } => format!("@{name}"),
            };
            tray = tray.push(
                container(text(label).font_size(11.0))
                    .pad(5.0)
                    .rounded(6.0)
                    .background(theme.background),
            );
        }
        col = col.push(tray);
    }

    let draft_preview = if composer.draft_text.is_empty() {
        "Ask anything, drop files, or type @ to connect tools..."
    } else {
        composer.draft_text.as_str()
    };
    col = col.push(
        container(text(draft_preview).font_size(13.5))
            .pad(10.0)
            .rounded(8.0)
            .background(theme.background),
    );

    let effort_label = match composer.effort {
        ThinkingEffort::Fast => "Fast",
        ThinkingEffort::Balanced => "Balanced",
        ThinkingEffort::DeepThink => "Deep Think",
        ThinkingEffort::Research => "Deep Research",
    };

    let controls = hstack(8.0)
        .push(button(&composer.selected_model.display_name).style(ButtonStyle::Secondary))
        .push(button(effort_label).style(ButtonStyle::Ghost))
        .push(button(if composer.web_search_enabled { "Web: On" } else { "Web: Off" }).style(ButtonStyle::Ghost))
        .push(button(if composer.canvas_mode_enabled { "Canvas: On" } else { "Canvas" }).style(ButtonStyle::Ghost))
        .push(text(format!("~{} tok", composer.estimated_tokens)).font_size(10.5))
        .push(if composer.can_send() {
            button("Send").style(ButtonStyle::Primary)
        } else {
            button("Live Voice").style(ButtonStyle::Primary)
        });

    col = col.push(controls);
    let mut next_id = 1u64;
    container(col)
        .pad(12.0)
        .rounded(12.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct WeatherCardRenderer;
    impl super::super::thread::MessagePartRenderer for WeatherCardRenderer {
        fn part_kind(&self) -> &str { "weather" }
        fn render(&self, payload: &str, theme: &ThemeTokens) -> ViewNode {
            let mut next_id = 900;
            container(text(format!("Weather: {payload}")).font_size(12.0))
                .pad(6.0)
                .background(theme.background)
                .into_node(&mut next_id)
        }
    }

    #[test]
    fn full_ai_chat_sidebar_thread_ocp_part_and_composer_render() {
        let theme = ThemeTokens::dark();
        let mut reg = MessagePartRegistry::default();
        reg.register(WeatherCardRenderer);

        let mut tree = ConversationTree::new("Astra UI Planning");
        let u = tree.append(
            None,
            MessageRole::User,
            None,
            vec![MessagePart::Text("Check Seattle weather and draft code".into())],
            StreamPhase::Complete { total_tokens: 9, elapsed_ms: 0 },
        );
        tree.append(
            Some(u),
            MessageRole::Assistant,
            Some("Gemini Pro".into()),
            vec![
                MessagePart::Custom { kind: "weather".into(), payload: "12C Light Rain".into() },
                MessagePart::ArtifactRef { artifact_id: "a1".into(), title: "Demo".into(), version: 1 },
            ],
            StreamPhase::Complete { total_tokens: 42, elapsed_ms: 1100 },
        );

        let sidebar = chat_sidebar_view(
            &["Astra Engine".into(), "Research".into()],
            &[SidebarChatEntry {
                id: "c1".into(),
                title: "Astra UI Planning".into(),
                folder: Some("Astra Engine".into()),
                pinned: true,
                active: true,
            }],
            &theme,
        );
        let thread = chat_thread_view(&tree, &reg, &theme);

        let mut composer = ComposerState::default();
        composer.attachments.push(ComposerAttachment::Image { name: "ui.png".into(), width: 1280, height: 720 });
        composer.set_draft("Compare layout engines");
        assert!(composer.can_send());
        let comp = chat_composer_view(&composer, &theme);

        let _ = (sidebar, thread, comp);
    }
}
