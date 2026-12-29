//! macOS Finder-style Miller-Column File Manager & QuickLook Preview.

use crate::ui::{container, hstack, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// Kind of filesystem entry shown in Miller columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsEntryKind {
    Folder,
    Code,
    Image,
    Document,
    Archive,
}

impl FsEntryKind {
    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Folder => "▸",
            Self::Code => "</>",
            Self::Image => "IMG",
            Self::Document => "DOC",
            Self::Archive => "ZIP",
        }
    }
}

/// Tree node representing a file or directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsNode {
    pub name: String,
    pub kind: FsEntryKind,
    pub size_bytes: u64,
    pub modified: String,
    pub preview_text: String,
    pub children: Vec<FsNode>,
}

impl FsNode {
    #[must_use]
    pub fn folder(name: impl Into<String>, children: Vec<FsNode>) -> Self {
        Self {
            name: name.into(),
            kind: FsEntryKind::Folder,
            size_bytes: 0,
            modified: "Today".into(),
            preview_text: String::new(),
            children,
        }
    }

    #[must_use]
    pub fn file(
        name: impl Into<String>,
        kind: FsEntryKind,
        size_bytes: u64,
        modified: impl Into<String>,
        preview_text: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            kind,
            size_bytes,
            modified: modified.into(),
            preview_text: preview_text.into(),
            children: Vec::new(),
        }
    }
}

/// Stateful Miller-column file browser + QuickLook state.
#[derive(Debug, Clone)]
pub struct MillerBrowserState {
    pub root: FsNode,
    /// Index chosen in each Miller column depth (e.g., `[0, 2]` -> `root.children[0].children[2]`).
    pub selected_path: Vec<usize>,
    pub quicklook_open: bool,
}

impl MillerBrowserState {
    #[must_use]
    pub fn new(root: FsNode) -> Self {
        let initial = if root.children.is_empty() { vec![] } else { vec![0] };
        Self {
            root,
            selected_path: initial,
            quicklook_open: true,
        }
    }

    /// Selects `item_idx` at Miller column `col_depth`, truncating deeper selections.
    pub fn select_in_column(&mut self, col_depth: usize, item_idx: usize) {
        self.selected_path.truncate(col_depth);
        self.selected_path.push(item_idx);
    }

    /// Returns the cascade of `(column_items, selected_index_in_column)` along `selected_path`.
    #[must_use]
    pub fn columns(&self) -> Vec<(&[FsNode], Option<usize>)> {
        let mut cols = Vec::new();
        let mut cur = &self.root;
        for (depth, &sel) in self.selected_path.iter().enumerate() {
            if cur.children.is_empty() {
                break;
            }
            let clamped = sel.min(cur.children.len() - 1);
            cols.push((cur.children.as_slice(), Some(clamped)));
            cur = &cur.children[clamped];
            if depth + 1 == self.selected_path.len() && cur.kind == FsEntryKind::Folder && !cur.children.is_empty() {
                cols.push((cur.children.as_slice(), None));
            }
        }
        if cols.is_empty() && !self.root.children.is_empty() {
            cols.push((self.root.children.as_slice(), None));
        }
        cols
    }

    /// Returns the currently selected leaf/folder node.
    #[must_use]
    pub fn selected_node(&self) -> Option<&FsNode> {
        let mut cur = &self.root;
        for &idx in &self.selected_path {
            cur = cur.children.get(idx)?;
        }
        Some(cur)
    }

    /// Formats the active breadcrumb path (e.g., `astra-ui / crates / astra / Cargo.toml`).
    #[must_use]
    pub fn breadcrumb_path(&self) -> String {
        let mut parts = vec![self.root.name.as_str()];
        let mut cur = &self.root;
        for &idx in &self.selected_path {
            if let Some(next) = cur.children.get(idx) {
                parts.push(next.name.as_str());
                cur = next;
            } else {
                break;
            }
        }
        parts.join(" / ")
    }
}

/// Renders the Finder breadcrumb path bar.
#[must_use]
pub fn finder_breadcrumb_view(state: &MillerBrowserState, theme: &ThemeTokens) -> impl View {
    container(Text::new(state.breadcrumb_path()).font_size(12.5))
        .pad(8.0)
        .rounded(6.0)
        .background(theme.surface)
}

/// Renders the cascading Miller columns view.
#[must_use]
pub fn miller_columns_view(state: &MillerBrowserState, theme: &ThemeTokens) -> impl View {
    let mut row = hstack(10.0);
    for (items, sel) in state.columns() {
        let mut col = vstack(4.0);
        for (idx, item) in items.iter().enumerate() {
            let active = sel == Some(idx);
            let bg = if active {
                Color::rgba(0.22, 0.44, 0.78, 0.72)
            } else {
                theme.background
            };
            col = col.push(
                container(
                    hstack(8.0)
                        .push(Text::new(item.kind.badge()).font_size(11.0))
                        .push(Text::new(&item.name).font_size(12.0)),
                )
                .pad(6.0)
                .rounded(5.0)
                .background(bg),
            );
        }
        row = row.push(
            container(col)
                .pad(8.0)
                .rounded(8.0)
                .background(theme.surface),
        );
    }
    row
}

/// Renders the macOS QuickLook preview pane for the currently selected node.
#[must_use]
pub fn quicklook_preview_view(state: &MillerBrowserState, theme: &ThemeTokens) -> impl View {
    let mut col = vstack(6.0).push(Text::new("QuickLook Preview").font_size(13.0));
    if let Some(node) = state.selected_node() {
        col = col
            .push(Text::new(&node.name).font_size(14.0))
            .push(Text::new(format!("Kind: {:?} • Modified: {}", node.kind, node.modified)).font_size(11.5));
        if node.kind == FsEntryKind::Folder {
            col = col.push(Text::new(format!("{} item(s) inside", node.children.len())).font_size(12.0));
        } else {
            col = col
                .push(Text::new(format!("Size: {} bytes", node.size_bytes)).font_size(11.5))
                .push(
                    container(Text::new(&node.preview_text).font_size(11.5))
                        .pad(8.0)
                        .rounded(6.0)
                        .background(theme.background),
                );
        }
    }
    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
