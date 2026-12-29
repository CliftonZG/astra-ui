//! Core Terminal Emulator & Multiplexer model: cell grid, SGR attributes,
//! scrollback buffer, Warp-style command blocks, and tmux-style split-pane tree.

use astra_style_layout::Color;

/// Default terminal foreground color (crisp light gray).
pub const TERM_DEFAULT_FG: Color = Color::rgba(0.88, 0.90, 0.94, 1.0);
/// Default terminal background color (deep obsidian).
pub const TERM_DEFAULT_BG: Color = Color::rgba(0.06, 0.07, 0.10, 1.0);

/// Text style flags for a single terminal cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CellAttr {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

/// One character cell in the terminal grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TermCell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub attr: CellAttr,
}

impl Default for TermCell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: TERM_DEFAULT_FG,
            bg: TERM_DEFAULT_BG,
            attr: CellAttr::default(),
        }
    }
}

/// Warp-style structured command block grouping a prompt, output range, and exit status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandBlock {
    pub id: u64,
    pub command: String,
    pub cwd: String,
    pub exit_code: Option<i32>,
    pub duration_ms: u32,
    pub start_line: usize,
    pub end_line: usize,
    pub collapsed: bool,
}

/// Terminal screen + scrollback buffer for a single pane.
#[derive(Debug, Clone)]
pub struct TermBuffer {
    pub cols: usize,
    pub rows: usize,
    pub cursor_row: usize,
    pub cursor_col: usize,
    pub current_fg: Color,
    pub current_bg: Color,
    pub current_attr: CellAttr,
    pub scrollback: Vec<Vec<TermCell>>,
    pub screen: Vec<Vec<TermCell>>,
    pub scroll_offset: usize,
    pub blocks: Vec<CommandBlock>,
    pub search_query: String,
    pub search_hits: Vec<(usize, usize)>,
    pub selection: Option<((usize, usize), (usize, usize))>,
    next_block_id: u64,
}

impl TermBuffer {
    #[must_use]
    pub fn new(cols: usize, rows: usize) -> Self {
        let cols = cols.max(10);
        let rows = rows.max(4);
        Self {
            cols,
            rows,
            cursor_row: 0,
            cursor_col: 0,
            current_fg: TERM_DEFAULT_FG,
            current_bg: TERM_DEFAULT_BG,
            current_attr: CellAttr::default(),
            scrollback: Vec::new(),
            screen: vec![vec![TermCell::default(); cols]; rows],
            scroll_offset: 0,
            blocks: Vec::new(),
            search_query: String::new(),
            search_hits: Vec::new(),
            selection: None,
            next_block_id: 1,
        }
    }

    /// Total logical lines (`scrollback.len() + screen.len()`).
    #[must_use]
    pub fn total_lines(&self) -> usize {
        self.scrollback.len() + self.screen.len()
    }

    /// Pushes the top screen line into scrollback and appends a blank line at the bottom.
    pub fn scroll_up_one(&mut self) {
        if !self.screen.is_empty() {
            let top = self.screen.remove(0);
            self.scrollback.push(top);
            if self.scrollback.len() > 2_000 {
                self.scrollback.remove(0);
            }
            self.screen.push(vec![TermCell::default(); self.cols]);
        }
    }

    /// Writes a single printable character at the cursor and advances the cursor.
    pub fn put_char(&mut self, ch: char) {
        if self.cursor_col >= self.cols {
            self.cursor_col = 0;
            self.newline();
        }
        let cell = TermCell {
            ch,
            fg: self.current_fg,
            bg: self.current_bg,
            attr: self.current_attr,
        };
        if let Some(row) = self.screen.get_mut(self.cursor_row) {
            if let Some(slot) = row.get_mut(self.cursor_col) {
                *slot = cell;
            }
        }
        self.cursor_col += 1;
    }

    /// Advances cursor down one row, scrolling if at the bottom margin.
    pub fn newline(&mut self) {
        if self.cursor_row + 1 >= self.rows {
            self.scroll_up_one();
        } else {
            self.cursor_row += 1;
        }
    }

    /// Clears the visible screen and resets cursor to `(0, 0)`.
    pub fn clear_screen(&mut self) {
        for row in &mut self.screen {
            row.fill(TermCell::default());
        }
        self.cursor_row = 0;
        self.cursor_col = 0;
    }

    /// Returns the plain text of a visible screen row (trimmed of trailing spaces).
    #[must_use]
    pub fn row_text(&self, row: usize) -> String {
        self.screen
            .get(row)
            .map(|r| {
                let s: String = r.iter().map(|c| c.ch).collect();
                s.trim_end().to_string()
            })
            .unwrap_or_default()
    }

    /// Allocates and appends a [`CommandBlock`] record.
    pub fn push_block(
        &mut self,
        command: impl Into<String>,
        cwd: impl Into<String>,
        exit_code: Option<i32>,
        duration_ms: u32,
        start_line: usize,
        end_line: usize,
    ) -> u64 {
        let id = self.next_block_id;
        self.next_block_id += 1;
        self.blocks.push(CommandBlock {
            id,
            command: command.into(),
            cwd: cwd.into(),
            exit_code,
            duration_ms,
            start_line,
            end_line,
            collapsed: false,
        });
        id
    }
}

/// Split direction for tmux-style multiplexer layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDir {
    Horizontal,
    Vertical,
}

/// Recursive binary split tree for multiplexed terminal panes.
#[derive(Debug, Clone)]
pub enum PaneNode {
    Leaf {
        pane_id: u64,
        title: String,
        cwd: String,
        buffer: Box<TermBuffer>,
    },
    Split {
        dir: SplitDir,
        ratio: f32,
        first: Box<PaneNode>,
        second: Box<PaneNode>,
    },
}

impl PaneNode {
    #[must_use]
    pub fn leaf(pane_id: u64, title: impl Into<String>, cwd: impl Into<String>, cols: usize, rows: usize) -> Self {
        Self::Leaf {
            pane_id,
            title: title.into(),
            cwd: cwd.into(),
            buffer: Box::new(TermBuffer::new(cols, rows)),
        }
    }

    /// Collects all leaf pane IDs in depth-first order.
    pub fn pane_ids(&self, out: &mut Vec<u64>) {
        match self {
            Self::Leaf { pane_id, .. } => out.push(*pane_id),
            Self::Split { first, second, .. } => {
                first.pane_ids(out);
                second.pane_ids(out);
            }
        }
    }

    /// Mutable lookup of a leaf buffer by `target_id`.
    pub fn buffer_mut(&mut self, target_id: u64) -> Option<&mut TermBuffer> {
        match self {
            Self::Leaf { pane_id, buffer, .. } if *pane_id == target_id => Some(buffer),
            Self::Leaf { .. } => None,
            Self::Split { first, second, .. } => {
                first.buffer_mut(target_id).or_else(|| second.buffer_mut(target_id))
            }
        }
    }

    /// Immutable lookup of a leaf buffer by `target_id`.
    #[must_use]
    pub fn buffer_ref(&self, target_id: u64) -> Option<&TermBuffer> {
        match self {
            Self::Leaf { pane_id, buffer, .. } if *pane_id == target_id => Some(buffer),
            Self::Leaf { .. } => None,
            Self::Split { first, second, .. } => {
                first.buffer_ref(target_id).or_else(|| second.buffer_ref(target_id))
            }
        }
    }

    /// Splits `target_id` into two panes along `dir`, returning `true` if found.
    pub fn split_pane(&mut self, target_id: u64, dir: SplitDir, new_leaf: PaneNode) -> bool {
        match self {
            Self::Leaf { pane_id, .. } if *pane_id == target_id => {
                let placeholder = Self::leaf(0, "", "", 10, 4);
                let existing = std::mem::replace(self, placeholder);
                *self = Self::Split {
                    dir,
                    ratio: 0.5,
                    first: Box::new(existing),
                    second: Box::new(new_leaf),
                };
                true
            }
            Self::Leaf { .. } => false,
            Self::Split { first, second, .. } => {
                if first.split_pane(target_id, dir, new_leaf.clone()) {
                    true
                } else {
                    second.split_pane(target_id, dir, new_leaf)
                }
            }
        }
    }
}

/// Top-level Ghostty/tmux session multiplexer holding the split tree and active pane.
#[derive(Debug, Clone)]
pub struct TermMultiplexer {
    pub session_name: String,
    pub root: PaneNode,
    pub active_pane: u64,
    next_pane_id: u64,
}

impl TermMultiplexer {
    #[must_use]
    pub fn new(session_name: impl Into<String>, cols: usize, rows: usize) -> Self {
        Self {
            session_name: session_name.into(),
            root: PaneNode::leaf(1, "zsh — main", "~/astra-ui", cols, rows),
            active_pane: 1,
            next_pane_id: 2,
        }
    }

    /// Splits the currently active pane along `dir` and focuses the new pane.
    pub fn split_active(&mut self, dir: SplitDir, title: impl Into<String>, cwd: impl Into<String>) -> u64 {
        let id = self.next_pane_id;
        self.next_pane_id += 1;
        let leaf = PaneNode::leaf(id, title, cwd, 64, 18);
        if self.root.split_pane(self.active_pane, dir, leaf) {
            self.active_pane = id;
        }
        id
    }

    /// Cycles focus to the next leaf pane in depth-first order.
    pub fn focus_next_pane(&mut self) -> u64 {
        let mut ids = Vec::new();
        self.root.pane_ids(&mut ids);
        if let Some(pos) = ids.iter().position(|&id| id == self.active_pane) {
            self.active_pane = ids[(pos + 1) % ids.len()];
        }
        self.active_pane
    }

    #[must_use]
    pub fn pane_count(&self) -> usize {
        let mut ids = Vec::new();
        self.root.pane_ids(&mut ids);
        ids.len()
    }

    pub fn active_buffer_mut(&mut self) -> Option<&mut TermBuffer> {
        self.root.buffer_mut(self.active_pane)
    }

    #[must_use]
    pub fn active_buffer(&self) -> Option<&TermBuffer> {
        self.root.buffer_ref(self.active_pane)
    }
}
