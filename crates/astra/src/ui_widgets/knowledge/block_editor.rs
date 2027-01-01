//! Interactive Notion / SiYuan / Logseq block-tree editor GUI.
//!
//! Includes an Open/Closed [`BlockPluginRegistry`] for custom block types & slash
//! commands, caret-anchored `/` slash menu, floating selection format toolbar,
//! 6-dot drag-and-drop placement targets, hoisted breadcrumb bar, and a live
//! backlinks footer panel.

use super::block_doc::{BlockDoc, BlockId, BlockKind, BlockNode, CalloutTone, EditorMode};
use super::inline_parse::{detect_active_trigger, parse_inline_spans, ActiveTrigger, InlineMark, TriggerKind};
use crate::math::math;
use crate::ui::{button, container, divider, hstack, text, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, CrossAlign, View, ViewExt, ViewNode};
use std::collections::BTreeMap;

/// Open/Closed plugin contract for registering custom block types and slash commands.
pub trait BlockPlugin: Send + Sync {
    fn kind_key(&self) -> &str;
    fn slash_command(&self) -> &str;
    fn label(&self) -> &str;
    fn description(&self) -> &str;
    fn default_text(&self) -> &str {
        ""
    }
    fn render_block(&self, node: &BlockNode, theme: &ThemeTokens) -> ViewNode;
}

/// Entry shown inside the caret-anchored `/` slash menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlashCommandItem {
    pub command: String,
    pub label: String,
    pub description: String,
    pub kind: BlockKind,
    pub default_text: String,
}

/// Open/Closed registry of built-in and custom [`BlockPlugin`]s.
pub struct BlockPluginRegistry {
    builtins: Vec<SlashCommandItem>,
    plugins: BTreeMap<String, Box<dyn BlockPlugin>>,
}

impl Default for BlockPluginRegistry {
    fn default() -> Self {
        Self::with_defaults()
    }
}

impl BlockPluginRegistry {
    #[must_use]
    pub fn with_defaults() -> Self {
        let mk = |cmd: &str, label: &str, desc: &str, kind: BlockKind, def: &str| SlashCommandItem {
            command: cmd.into(),
            label: label.into(),
            description: desc.into(),
            kind,
            default_text: def.into(),
        };
        let builtins = vec![
            mk("h1", "Heading 1", "Large section heading", BlockKind::Heading(1), ""),
            mk("h2", "Heading 2", "Medium section heading", BlockKind::Heading(2), ""),
            mk("todo", "To-do list", "Track tasks with a checkbox", BlockKind::Todo { checked: false }, ""),
            mk("toggle", "Toggle list", "Collapsible nested outline", BlockKind::Toggle, ""),
            mk(
                "callout",
                "Callout",
                "Highlighted note box with icon",
                BlockKind::Callout { icon: "i".into(), tone: CalloutTone::Info },
                "",
            ),
            mk(
                "code",
                "Code block",
                "Syntax-highlighted code snippet",
                BlockKind::Code { language: "rust".into() },
                "",
            ),
            mk("math", "Math equation", "Display TeX formula block", BlockKind::MathDisplay, "\\frac{a}{b}"),
            mk("quote", "Quote", "Indented blockquote", BlockKind::Quote, ""),
            mk("divider", "Divider", "Horizontal visual separator", BlockKind::Divider, ""),
        ];
        Self { builtins, plugins: BTreeMap::new() }
    }

    pub fn register<P: BlockPlugin + 'static>(&mut self, plugin: P) {
        self.plugins.insert(plugin.kind_key().to_string(), Box::new(plugin));
    }

    #[must_use]
    pub fn filter_commands(&self, query: &str) -> Vec<SlashCommandItem> {
        let q = query.trim().to_ascii_lowercase();
        let mut items = self.builtins.clone();
        for (key, plugin) in &self.plugins {
            items.push(SlashCommandItem {
                command: plugin.slash_command().to_string(),
                label: plugin.label().to_string(),
                description: plugin.description().to_string(),
                kind: BlockKind::Custom(key.clone()),
                default_text: plugin.default_text().to_string(),
            });
        }
        if q.is_empty() {
            return items;
        }
        items
            .into_iter()
            .filter(|it| {
                it.command.to_ascii_lowercase().contains(&q)
                    || it.label.to_ascii_lowercase().contains(&q)
                    || it.description.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    #[must_use]
    pub fn render_custom(&self, key: &str, node: &BlockNode, theme: &ThemeTokens) -> Option<ViewNode> {
        self.plugins.get(key).map(|p| p.render_block(node, theme))
    }
}

/// Drop target indicator shown while dragging a block via its 6-dot handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockDropTarget {
    Above(BlockId),
    Below(BlockId),
    ChildOf(BlockId),
    SplitColumnRight(BlockId),
}

/// Active GUI state for the block editor (slash menu, floating toolbar, drag handle).
#[derive(Debug, Clone, Default)]
pub struct BlockEditorState {
    pub active_trigger: Option<ActiveTrigger>,
    pub slash_selected_index: usize,
    pub show_floating_format_bar: bool,
    pub dragging_block: Option<BlockId>,
    pub drop_target: Option<BlockDropTarget>,
    pub show_backlinks_panel: bool,
}

impl BlockEditorState {
    #[must_use]
    pub fn new() -> Self {
        Self { show_backlinks_panel: true, ..Self::default() }
    }

    pub fn sync_from_doc(&mut self, doc: &BlockDoc) {
        self.show_floating_format_bar = doc.selection.is_some_and(|sel| !sel.is_collapsed());
        self.active_trigger = doc.selection.and_then(|sel| {
            if !sel.is_collapsed() {
                return None;
            }
            let node = doc.get(sel.focus_block)?;
            detect_active_trigger(sel.focus_block, &node.text, sel.focus_offset)
        });
        self.slash_selected_index = 0;
    }

    pub fn apply_slash_command(&mut self, doc: &mut BlockDoc, item: &SlashCommandItem) -> bool {
        let Some(trig) = self.active_trigger.clone() else {
            return false;
        };
        if trig.kind != TriggerKind::Slash {
            return false;
        }
        if let Some(node) = doc.get_mut(trig.block_id) {
            node.kind = item.kind.clone();
            if trig.start_byte <= node.text.len() {
                node.text.truncate(trig.start_byte);
            }
            if node.text.trim().is_empty() && !item.default_text.is_empty() {
                node.text = item.default_text.clone();
            }
            self.active_trigger = None;
            return true;
        }
        false
    }
}

/// Renders a complete Notion / SiYuan / Logseq block-tree editor view.
#[must_use]
pub fn block_editor_view(
    doc: &BlockDoc,
    state: &BlockEditorState,
    registry: &BlockPluginRegistry,
    theme: &ThemeTokens,
) -> ViewNode {
    let mut root = vstack(6.0);

    // 1. Breadcrumb bar (Logseq/Workflowy hoisting + editor mode indicator)
    let mut crumb_row = hstack(6.0);
    for (idx, (_, label)) in doc.breadcrumbs().into_iter().enumerate() {
        if idx > 0 {
            crumb_row = crumb_row.push(text("/").font_size(12.0));
        }
        let short = if label.len() > 28 { format!("{}...", &label[..25]) } else { label };
        crumb_row = crumb_row.push(text(short).font_size(12.0));
    }
    let mode_label = match doc.mode {
        EditorMode::LivePreview => "Live Preview",
        EditorMode::Wysiwyg => "WYSIWYG",
        EditorMode::Source => "Source",
    };
    crumb_row = crumb_row.push(
        container(text(mode_label).font_size(11.0))
            .pad(4.0)
            .rounded(6.0)
            .background(theme.surface),
    );
    root = root.push(crumb_row);

    // 2. Document Title
    root = root.push(text(&doc.title).font_size(24.0));

    // 3. Floating Selection Format Bar
    if state.show_floating_format_bar {
        let bar = hstack(4.0)
            .push(button("B").style(ButtonStyle::Ghost))
            .push(button("I").style(ButtonStyle::Ghost))
            .push(button("</>").style(ButtonStyle::Ghost))
            .push(button("Highlight").style(ButtonStyle::Ghost))
            .push(button("[[Link]]").style(ButtonStyle::Ghost))
            .push(button("$Math$").style(ButtonStyle::Ghost));
        root = root.push(container(bar).pad(6.0).rounded(8.0).background(theme.surface));
    }

    // 4. Visible Block Tree Rows
    let selected_ids = doc.selected_block_ids();
    for row in doc.visible_blocks() {
        let Some(node) = doc.get(row.id) else {
            continue;
        };
        let is_selected = selected_ids.contains(&row.id);
        let handle = if row.has_children {
            if row.collapsed { "▸ ::" } else { "▾ ::" }
        } else {
            "  ::"
        };
        let mut line = hstack(6.0).push(text(handle).font_size(11.0));
        let sel_bg = if is_selected {
            Color::rgba(theme.accent.r, theme.accent.g, theme.accent.b, 0.16)
        } else {
            Color::rgba(0.0, 0.0, 0.0, 0.0)
        };
        let wrapped = container(render_block_body(doc, node, registry, theme))
            .pad(4.0)
            .rounded(6.0)
            .background(sel_bg);
        line = line.push(wrapped);

        let indent_pad = ((row.depth as f32) * 5.0).min(36.0);
        let is_drop = matches!(
            state.drop_target,
            Some(
                BlockDropTarget::Above(tid)
                    | BlockDropTarget::Below(tid)
                    | BlockDropTarget::ChildOf(tid)
                    | BlockDropTarget::SplitColumnRight(tid)
            ) if tid == row.id
        );
        let drop_bg = if is_drop {
            Color::rgba(0.25, 0.55, 0.98, 0.22)
        } else {
            Color::rgba(0.0, 0.0, 0.0, 0.0)
        };
        let row_box = container(line).pad(indent_pad).background(drop_bg);
        root = root.push(row_box);
    }

    // 5. Caret-Anchored Slash Command Popup
    if let Some(trig) = &state.active_trigger {
        if trig.kind == TriggerKind::Slash {
            let items = registry.filter_commands(&trig.query);
            let mut menu = vstack(4.0)
                .push(text(format!("Slash Commands (/{})", trig.query)).font_size(11.0));
            for (i, item) in items.iter().take(6).enumerate() {
                let bg = if i == state.slash_selected_index {
                    theme.surface
                } else {
                    Color::rgba(0.0, 0.0, 0.0, 0.0)
                };
                let entry = hstack(8.0)
                    .push(text(format!("/{}", item.command)).font_size(12.0))
                    .push(text(&item.label).font_size(12.0))
                    .push(text(&item.description).font_size(11.0));
                menu = menu.push(container(entry).pad(6.0).rounded(6.0).background(bg));
            }
            root = root.push(container(menu).pad(8.0).rounded(10.0).background(theme.surface));
        }
    }

    // 6. Collapsible Backlinks & Linked Mentions Footer
    if state.show_backlinks_panel {
        let index = doc.build_backlink_index();
        let total_links: usize = index.page_backlinks.values().map(Vec::len).sum();
        root = root.push(divider()).push(
            hstack(12.0)
                .push(text(format!("Linked References ({total_links})")).font_size(12.0))
                .push(text(format!("Tags ({})", index.tag_blocks.len())).font_size(12.0)),
        );
    }

    let mut next_id = 1u64;
    container(root)
        .pad(14.0)
        .rounded(12.0)
        .background(theme.background)
        .into_node(&mut next_id)
}

fn render_block_body(
    doc: &BlockDoc,
    node: &BlockNode,
    registry: &BlockPluginRegistry,
    theme: &ThemeTokens,
) -> ViewNode {
    let mut next_id = 10_000u64.wrapping_add(node.id.0.wrapping_mul(37));
    match &node.kind {
        BlockKind::Custom(key) => registry
            .render_custom(key, node, theme)
            .unwrap_or_else(|| text(&node.text).into_node(&mut next_id)),
        BlockKind::Divider => divider().into_node(&mut next_id),
        BlockKind::Heading(level) => {
            let size = match level { 1 => 22.0, 2 => 18.0, 3 => 15.5, _ => 14.0 };
            text(&node.text).font_size(size).into_node(&mut next_id)
        }
        BlockKind::Todo { checked } => hstack(6.0)
            .push(text(if *checked { "[x]" } else { "[ ]" }))
            .push(text(&node.text))
            .into_node(&mut next_id),
        BlockKind::Bullet => hstack(6.0)
            .push(text("•"))
            .push(render_inline_row(&node.text, doc.mode))
            .into_node(&mut next_id),
        BlockKind::Quote => container(text(&node.text))
            .pad(8.0)
            .rounded(6.0)
            .background(theme.surface)
            .into_node(&mut next_id),
        BlockKind::Callout { icon, tone } => {
            let tint = match tone {
                CalloutTone::Info => Color::rgba(0.22, 0.52, 0.95, 0.14),
                CalloutTone::Tip => Color::rgba(0.18, 0.72, 0.45, 0.14),
                CalloutTone::Warning => Color::rgba(0.95, 0.68, 0.18, 0.16),
                CalloutTone::Danger => Color::rgba(0.92, 0.28, 0.30, 0.16),
                CalloutTone::Quote => theme.surface,
            };
            container(hstack(8.0).push(text(icon)).push(text(&node.text)))
                .pad(10.0)
                .rounded(8.0)
                .background(tint)
                .into_node(&mut next_id)
        }
        BlockKind::SyncedRef { target } => container(
            hstack(6.0)
                .push(text("⇄"))
                .push(text(doc.resolve_display_text(*target))),
        )
        .pad(6.0)
        .rounded(6.0)
        .background(Color::rgba(0.75, 0.35, 0.92, 0.14))
        .into_node(&mut next_id),
        BlockKind::Code { language } => container(
            vstack(4.0)
                .push(text(language).font_size(10.0))
                .push(text(&node.text).font_size(12.5)),
        )
        .pad(8.0)
        .rounded(8.0)
        .background(theme.surface)
        .into_node(&mut next_id),
        BlockKind::MathDisplay if doc.mode == EditorMode::Source => {
            text(&node.text).into_node(&mut next_id)
        }
        BlockKind::MathDisplay => container(math(&node.text).display())
            .pad(8.0)
            .rounded(8.0)
            .background(theme.surface)
            .into_node(&mut next_id),
        _ => render_inline_row(&node.text, doc.mode).into_node(&mut next_id),
    }
}

fn render_inline_row(raw: &str, mode: EditorMode) -> ViewNode {
    let mut next_id = 90_000u64;
    if mode == EditorMode::Source {
        return text(raw).into_node(&mut next_id);
    }
    let mut row = hstack(2.0).align_items(CrossAlign::Center);
    for span in parse_inline_spans(raw) {
        let label = match span.mark {
            InlineMark::Code => format!("`{}`", span.text),
            InlineMark::PageLink(_) | InlineMark::BlockRef(_) => format!("[{}]", span.text),
            InlineMark::InlineMath => {
                let source = &raw[span.raw_start..span.raw_end];
                row = row.push(math(source).font_size(16.0));
                continue;
            }
            _ => span.text,
        };
        row = row.push(text(label));
    }
    row.into_node(&mut next_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::block_doc::CrossBlockSelection;

    struct MermaidPlugin;
    impl BlockPlugin for MermaidPlugin {
        fn kind_key(&self) -> &str { "mermaid" }
        fn slash_command(&self) -> &str { "mermaid" }
        fn label(&self) -> &str { "Mermaid Diagram" }
        fn description(&self) -> &str { "Flowchart or sequence diagram" }
        fn default_text(&self) -> &str { "graph TD; A-->B;" }
        fn render_block(&self, node: &BlockNode, _theme: &ThemeTokens) -> ViewNode {
            let mut next_id = 500;
            container(text(format!("[Mermaid] {}", node.text)))
                .pad(6.0)
                .into_node(&mut next_id)
        }
    }

    #[test]
    fn ocp_block_plugin_slash_command_and_editor_render() {
        let mut reg = BlockPluginRegistry::with_defaults();
        reg.register(MermaidPlugin);
        let hits = reg.filter_commands("merm");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].command, "mermaid");

        let mut doc = BlockDoc::new("Workspace");
        let b1 = doc.insert_block(None, BlockKind::Paragraph, "/merm");
        doc.selection = Some(CrossBlockSelection::caret(b1, 5));

        let mut state = BlockEditorState::new();
        state.sync_from_doc(&doc);
        assert!(state.active_trigger.is_some());
        assert!(state.apply_slash_command(&mut doc, &hits[0]));
        assert_eq!(doc.get(b1).unwrap().kind, BlockKind::Custom("mermaid".into()));
        assert_eq!(doc.get(b1).unwrap().text, "graph TD; A-->B;");

        let _view = block_editor_view(&doc, &state, &reg, &ThemeTokens::dark());
    }
}
