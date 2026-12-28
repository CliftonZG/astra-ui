//! Block-tree document model for Notion / SiYuan / Logseq-style GUI editors.
//!
//! Normalized tree of typed blocks with O(1) reparenting, folding, block hoisting
//! (zoom-in with breadcrumbs), cross-block selection, live transclusions, and an
//! inverted backlink/reference/tag index.

use super::inline_parse::{parse_inline_spans, InlineMark};
use std::collections::{BTreeMap, BTreeSet};

/// Stable identifier for a block inside a [`BlockDoc`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId(pub u64);

/// Visual rendering mode for inline rich text (Obsidian / Logseq / Notion).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorMode {
    #[default]
    LivePreview,
    Wysiwyg,
    Source,
}

/// Visual tone for callout blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CalloutTone {
    #[default]
    Info,
    Tip,
    Warning,
    Danger,
    Quote,
}

/// Built-in and extensible block kinds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum BlockKind {
    #[default]
    Paragraph,
    Heading(u8),
    Bullet,
    Numbered,
    Todo { checked: bool },
    Toggle,
    Quote,
    Callout { icon: String, tone: CalloutTone },
    Code { language: String },
    MathDisplay,
    Divider,
    /// Live transclusion / Notion Synced Block pointing at `target`.
    SyncedRef { target: BlockId },
    /// Side-by-side column container (Notion multi-column layout).
    ColumnRow,
    Embed { url: String, title: String },
    /// Open/Closed extension hook handled by [`super::block_editor::BlockPluginRegistry`].
    Custom(String),
}

/// Selection that can span across multiple blocks in the visible outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrossBlockSelection {
    pub anchor_block: BlockId,
    pub anchor_offset: usize,
    pub focus_block: BlockId,
    pub focus_offset: usize,
}

impl CrossBlockSelection {
    #[must_use]
    pub const fn caret(block: BlockId, offset: usize) -> Self {
        Self { anchor_block: block, anchor_offset: offset, focus_block: block, focus_offset: offset }
    }
    #[must_use]
    pub const fn is_collapsed(&self) -> bool {
        self.anchor_block.0 == self.focus_block.0 && self.anchor_offset == self.focus_offset
    }
}

/// Single node inside a [`BlockDoc`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockNode {
    pub id: BlockId,
    pub parent: Option<BlockId>,
    pub children: Vec<BlockId>,
    pub kind: BlockKind,
    pub text: String,
    pub collapsed: bool,
    pub properties: BTreeMap<String, String>,
}

/// Flattened visible row produced for rendering a [`BlockDoc`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleBlockRow {
    pub id: BlockId,
    pub depth: usize,
    pub has_children: bool,
    pub collapsed: bool,
}

/// Inverted link, block-reference, and tag index derived from a [`BlockDoc`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BacklinkIndex {
    pub page_backlinks: BTreeMap<String, Vec<BlockId>>,
    pub block_backlinks: BTreeMap<BlockId, Vec<BlockId>>,
    pub tag_blocks: BTreeMap<String, Vec<BlockId>>,
    pub page_titles: BTreeSet<String>,
}

impl BacklinkIndex {
    #[must_use]
    pub fn unresolved_pages(&self) -> Vec<String> {
        self.page_backlinks
            .keys()
            .filter(|k| !self.page_titles.contains(*k))
            .cloned()
            .collect()
    }
}

/// Normalized block-tree document supporting Notion/SiYuan/Logseq editing ops.
#[derive(Debug, Clone)]
pub struct BlockDoc {
    pub title: String,
    pub mode: EditorMode,
    pub roots: Vec<BlockId>,
    pub hoisted: Option<BlockId>,
    pub selection: Option<CrossBlockSelection>,
    nodes: BTreeMap<BlockId, BlockNode>,
    next_id: u64,
}

impl Default for BlockDoc {
    fn default() -> Self {
        Self::new("Untitled")
    }
}

impl BlockDoc {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            mode: EditorMode::LivePreview,
            roots: Vec::new(),
            hoisted: None,
            selection: None,
            nodes: BTreeMap::new(),
            next_id: 1,
        }
    }

    pub fn insert_block(
        &mut self,
        parent: Option<BlockId>,
        kind: BlockKind,
        text: impl Into<String>,
    ) -> BlockId {
        let id = BlockId(self.next_id);
        self.next_id += 1;
        self.nodes.insert(
            id,
            BlockNode {
                id,
                parent,
                children: Vec::new(),
                kind,
                text: text.into(),
                collapsed: false,
                properties: BTreeMap::new(),
            },
        );
        match parent {
            Some(pid) => {
                if let Some(p) = self.nodes.get_mut(&pid) {
                    p.children.push(id);
                } else {
                    self.roots.push(id);
                }
            }
            None => self.roots.push(id),
        }
        id
    }

    #[must_use]
    pub fn get(&self, id: BlockId) -> Option<&BlockNode> { self.nodes.get(&id) }
    pub fn get_mut(&mut self, id: BlockId) -> Option<&mut BlockNode> { self.nodes.get_mut(&id) }
    #[must_use]
    pub fn len(&self) -> usize { self.nodes.len() }
    #[must_use]
    pub fn is_empty(&self) -> bool { self.nodes.is_empty() }
    pub fn iter(&self) -> impl Iterator<Item = &BlockNode> { self.nodes.values() }

    /// Resolves live transcluded text for a `SyncedRef` (with cycle guard).
    #[must_use]
    pub fn resolve_display_text(&self, id: BlockId) -> String {
        let mut current = id;
        for _ in 0..8 {
            let Some(node) = self.nodes.get(&current) else {
                return String::new();
            };
            if let BlockKind::SyncedRef { target } = node.kind {
                current = target;
            } else {
                return node.text.clone();
            }
        }
        String::new()
    }

    /// Splits a block at `byte_offset` (Enter key), inserting a sibling right after it.
    pub fn split_block(&mut self, id: BlockId, byte_offset: usize) -> Option<BlockId> {
        let (parent, right_text) = {
            let node = self.nodes.get_mut(&id)?;
            let idx = byte_offset.min(node.text.len());
            let safe = if node.text.is_char_boundary(idx) { idx } else { node.text.len() };
            (node.parent, node.text.split_off(safe))
        };
        let new_id = BlockId(self.next_id);
        self.next_id += 1;
        self.nodes.insert(
            new_id,
            BlockNode {
                id: new_id,
                parent,
                children: Vec::new(),
                kind: BlockKind::Paragraph,
                text: right_text,
                collapsed: false,
                properties: BTreeMap::new(),
            },
        );
        let siblings = match parent {
            Some(pid) => &mut self.nodes.get_mut(&pid)?.children,
            None => &mut self.roots,
        };
        if let Some(pos) = siblings.iter().position(|&x| x == id) {
            siblings.insert(pos + 1, new_id);
        } else {
            siblings.push(new_id);
        }
        self.selection = Some(CrossBlockSelection::caret(new_id, 0));
        Some(new_id)
    }

    /// Merges `id` into the immediately preceding visible block (Backspace at offset 0).
    pub fn merge_with_previous(&mut self, id: BlockId) -> Option<BlockId> {
        let visible = self.visible_blocks();
        let pos = visible.iter().position(|r| r.id == id)?;
        if pos == 0 {
            return None;
        }
        let prev_id = visible[pos - 1].id;
        let removed = self.nodes.remove(&id)?;
        match removed.parent {
            Some(pid) => {
                if let Some(p) = self.nodes.get_mut(&pid) {
                    p.children.retain(|&c| c != id);
                }
            }
            None => self.roots.retain(|&c| c != id),
        }
        let caret_offset = self.nodes.get(&prev_id).map_or(0, |n| n.text.len());
        if let Some(prev) = self.nodes.get_mut(&prev_id) {
            prev.text.push_str(&removed.text);
            prev.children.extend(removed.children.iter().copied());
        }
        for cid in removed.children {
            if let Some(c) = self.nodes.get_mut(&cid) {
                c.parent = Some(prev_id);
            }
        }
        self.selection = Some(CrossBlockSelection::caret(prev_id, caret_offset));
        Some(prev_id)
    }

    pub fn indent(&mut self, id: BlockId) -> bool {
        let Some(parent) = self.nodes.get(&id).map(|n| n.parent) else {
            return false;
        };
        let siblings = match parent {
            Some(pid) => self.nodes.get(&pid).map(|p| p.children.clone()).unwrap_or_default(),
            None => self.roots.clone(),
        };
        let Some(pos) = siblings.iter().position(|&x| x == id) else {
            return false;
        };
        if pos == 0 {
            return false;
        }
        self.move_block(id, Some(siblings[pos - 1]), usize::MAX)
    }

    pub fn outdent(&mut self, id: BlockId) -> bool {
        let Some(old_parent) = self.nodes.get(&id).and_then(|n| n.parent) else {
            return false;
        };
        let grand_parent = self.nodes.get(&old_parent).and_then(|n| n.parent);
        let idx = match grand_parent {
            Some(gp) => self
                .nodes
                .get(&gp)
                .and_then(|g| g.children.iter().position(|&x| x == old_parent))
                .map_or(usize::MAX, |i| i + 1),
            None => self
                .roots
                .iter()
                .position(|&x| x == old_parent)
                .map_or(usize::MAX, |i| i + 1),
        };
        self.move_block(id, grand_parent, idx)
    }

    pub fn move_block(&mut self, id: BlockId, new_parent: Option<BlockId>, index: usize) -> bool {
        if !self.nodes.contains_key(&id) || new_parent == Some(id) {
            return false;
        }
        let mut cursor = new_parent;
        while let Some(anc) = cursor {
            if anc == id {
                return false;
            }
            cursor = self.nodes.get(&anc).and_then(|n| n.parent);
        }
        let old_parent = self.nodes.get(&id).and_then(|n| n.parent);
        match old_parent {
            Some(pid) => {
                if let Some(p) = self.nodes.get_mut(&pid) {
                    p.children.retain(|&c| c != id);
                }
            }
            None => self.roots.retain(|&c| c != id),
        }
        if let Some(node) = self.nodes.get_mut(&id) {
            node.parent = new_parent;
        }
        match new_parent {
            Some(pid) => {
                if let Some(p) = self.nodes.get_mut(&pid) {
                    let pos = index.min(p.children.len());
                    p.children.insert(pos, id);
                }
            }
            None => {
                let pos = index.min(self.roots.len());
                self.roots.insert(pos, id);
            }
        }
        true
    }

    pub fn toggle_fold(&mut self, id: BlockId) -> bool {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.collapsed = !n.collapsed;
            return n.collapsed;
        }
        false
    }

    pub fn hoist(&mut self, target: Option<BlockId>) {
        self.hoisted = target.filter(|id| self.nodes.contains_key(id));
    }

    #[must_use]
    pub fn breadcrumbs(&self) -> Vec<(Option<BlockId>, String)> {
        let mut trail = vec![(None, self.title.clone())];
        let Some(mut curr) = self.hoisted else {
            return trail;
        };
        let mut chain = Vec::new();
        while let Some(node) = self.nodes.get(&curr) {
            chain.push((Some(node.id), node.text.clone()));
            match node.parent {
                Some(p) => curr = p,
                None => break,
            }
        }
        chain.reverse();
        trail.extend(chain);
        trail
    }

    #[must_use]
    pub fn visible_blocks(&self) -> Vec<VisibleBlockRow> {
        let mut out = Vec::new();
        let starts: Vec<BlockId> = match self.hoisted {
            Some(hid) => vec![hid],
            None => self.roots.clone(),
        };
        for rid in starts {
            self.collect_visible(rid, 0, &mut out);
        }
        out
    }

    fn collect_visible(&self, id: BlockId, depth: usize, out: &mut Vec<VisibleBlockRow>) {
        let Some(node) = self.nodes.get(&id) else {
            return;
        };
        out.push(VisibleBlockRow {
            id,
            depth,
            has_children: !node.children.is_empty(),
            collapsed: node.collapsed,
        });
        if !node.collapsed {
            for &cid in &node.children {
                self.collect_visible(cid, depth + 1, out);
            }
        }
    }

    #[must_use]
    pub fn selected_block_ids(&self) -> Vec<BlockId> {
        let Some(sel) = self.selection else {
            return Vec::new();
        };
        let vis = self.visible_blocks();
        let (Some(a), Some(b)) = (
            vis.iter().position(|r| r.id == sel.anchor_block),
            vis.iter().position(|r| r.id == sel.focus_block),
        ) else {
            return Vec::new();
        };
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        vis[lo..=hi].iter().map(|r| r.id).collect()
    }

    #[must_use]
    pub fn build_backlink_index(&self) -> BacklinkIndex {
        let mut idx = BacklinkIndex::default();
        idx.page_titles.insert(self.title.clone());
        for node in self.nodes.values() {
            if let BlockKind::SyncedRef { target } = node.kind {
                idx.block_backlinks.entry(target).or_default().push(node.id);
            }
            for span in parse_inline_spans(&node.text) {
                match span.mark {
                    InlineMark::PageLink(p) => idx.page_backlinks.entry(p).or_default().push(node.id),
                    InlineMark::BlockRef(t) => idx.block_backlinks.entry(t).or_default().push(node.id),
                    InlineMark::Tag(t) => idx.tag_blocks.entry(t).or_default().push(node.id),
                    _ => {}
                }
            }
        }
        idx
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::inline_parse::{detect_active_trigger, TriggerKind};

    #[test]
    fn block_tree_split_merge_indent_outdent_and_hoist() {
        let mut doc = BlockDoc::new("Daily Note");
        let a = doc.insert_block(None, BlockKind::Heading(1), "Roadmap");
        let b = doc.insert_block(None, BlockKind::Bullet, "Build [[Graph View]] #astra");
        let c = doc.split_block(b, 5).unwrap();
        assert_eq!(doc.get(b).unwrap().text, "Build");
        assert_eq!(doc.get(c).unwrap().text, " [[Graph View]] #astra");

        assert!(doc.indent(c));
        doc.hoist(Some(b));
        assert_eq!(doc.breadcrumbs().len(), 2);
        assert_eq!(doc.visible_blocks().len(), 2);

        doc.hoist(None);
        assert!(doc.outdent(c));
        assert_eq!(doc.merge_with_previous(c), Some(b));
        assert_eq!(doc.get(b).unwrap().text, "Build [[Graph View]] #astra");
        assert!(doc.get(a).is_some());
    }

    #[test]
    fn inline_parser_triggers_and_backlink_index() {
        let mut doc = BlockDoc::new("Architecture");
        let b1 = doc.insert_block(
            None,
            BlockKind::Paragraph,
            "See **core** [[Design]] and ((1)) with $E=mc^2$ #gui @alice",
        );
        let spans = parse_inline_spans(&doc.get(b1).unwrap().text);
        assert!(spans.iter().any(|s| matches!(s.mark, InlineMark::Bold)));
        assert!(spans
            .iter()
            .any(|s| matches!(&s.mark, InlineMark::PageLink(p) if p == "Design")));

        let idx = doc.build_backlink_index();
        assert_eq!(idx.page_backlinks.get("Design"), Some(&vec![b1]));
        assert_eq!(idx.unresolved_pages(), vec!["Design".to_string()]);
        assert_eq!(idx.tag_blocks.get("gui"), Some(&vec![b1]));

        let trig = detect_active_trigger(b1, "hello /cal", 10).unwrap();
        assert_eq!(trig.kind, TriggerKind::Slash);
        assert_eq!(trig.query, "cal");
    }
}
