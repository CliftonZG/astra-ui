//! IDE-grade interactive state models: editable text buffer, scroll offset, and tree view.

use serde::{Deserialize, Serialize};

/// Editable UTF-8 text buffer with character-safe cursor movement for inputs and code editors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextInputState {
    pub text: String,
    pub cursor: usize,
}

impl TextInputState {
    #[must_use]
    pub fn new(initial: impl Into<String>) -> Self {
        let text = initial.into();
        let cursor = text.len();
        Self { text, cursor }
    }

    /// Inserts a character at the cursor position and advances the cursor.
    pub fn insert_char(&mut self, ch: char) {
        self.text.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
    }

    /// Inserts a newline at the cursor position.
    pub fn newline(&mut self) {
        self.insert_char('\n');
    }

    /// Deletes the character immediately before the cursor.
    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let prev = self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(idx, _)| idx);
        self.text.remove(prev);
        self.cursor = prev;
    }

    /// Moves the cursor one Unicode scalar value left.
    pub fn move_left(&mut self) {
        if self.cursor == 0 {
            return;
        }
        self.cursor = self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(idx, _)| idx);
    }

    /// Moves the cursor one Unicode scalar value right.
    pub fn move_right(&mut self) {
        if self.cursor >= self.text.len() {
            return;
        }
        if let Some(ch) = self.text[self.cursor..].chars().next() {
            self.cursor += ch.len_utf8();
        }
    }

    /// Returns `(line, column)` 1-based coordinates for the current cursor.
    #[must_use]
    pub fn line_col(&self) -> (usize, usize) {
        let before = &self.text[..self.cursor];
        let line = before.bytes().filter(|&b| b == b'\n').count() + 1;
        let col = before
            .rsplit('\n')
            .next()
            .map_or(1, |seg| seg.chars().count() + 1);
        (line, col)
    }

    /// Replaces the buffer content and moves the cursor to the end.
    pub fn set_text(&mut self, next: impl Into<String>) {
        self.text = next.into();
        self.cursor = self.text.len();
    }
}

/// Geometry and visibility for a proportional overlay scrollbar thumb.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollThumbMetrics {
    /// Thumb offset from the start of the track in logical pixels.
    pub offset: f32,
    /// Thumb length along the scroll axis in logical pixels.
    pub length: f32,
    /// Whether the content overflows the viewport and the scrollbar should be shown.
    pub visible: bool,
}

/// Clamped vertical scroll state for clipped IDE panels and editors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ScrollState {
    pub offset_y: f32,
}

impl ScrollState {
    #[must_use]
    pub const fn new() -> Self {
        Self { offset_y: 0.0 }
    }

    /// Applies a scroll delta in logical pixels, clamped cleanly to `[0, max_scroll]`.
    pub fn scroll_by(&mut self, delta_y: f32, viewport_h: f32, content_h: f32) {
        let max_scroll = (content_h - viewport_h).max(0.0);
        self.offset_y = (self.offset_y + delta_y).clamp(0.0, max_scroll);
    }

    /// Computes proportional overlay scrollbar thumb metrics for the current scroll offset.
    ///
    /// Returns a hidden metric (`visible: false`, zero offset/length) when content fits in the
    /// viewport or when `viewport_h` / `track_len` are non-positive.
    #[must_use]
    pub fn thumb_metrics(
        &self,
        viewport_h: f32,
        content_h: f32,
        track_len: f32,
        min_thumb: f32,
    ) -> ScrollThumbMetrics {
        if content_h <= viewport_h || viewport_h <= 0.0 || track_len <= 0.0 {
            return ScrollThumbMetrics {
                offset: 0.0,
                length: 0.0,
                visible: false,
            };
        }
        let length =
            (viewport_h / content_h * track_len).clamp(min_thumb.min(track_len), track_len);
        let progress = (self.offset_y / (content_h - viewport_h)).clamp(0.0, 1.0);
        let offset = progress * (track_len - length);
        ScrollThumbMetrics {
            offset,
            length,
            visible: true,
        }
    }
}

/// Single flattened row node inside a [`TreeViewState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeNode {
    pub id: String,
    pub label: String,
    pub is_dir: bool,
    pub depth: usize,
    pub expanded: bool,
}

/// Stateful file/outline tree supporting expand/collapse and selection.
#[derive(Debug, Clone, Default)]
pub struct TreeViewState {
    pub nodes: Vec<TreeNode>,
    pub selected_id: Option<String>,
}

impl TreeViewState {
    #[must_use]
    pub fn new(nodes: Vec<TreeNode>) -> Self {
        Self {
            nodes,
            selected_id: None,
        }
    }

    /// Returns only rows whose ancestor directories are expanded.
    #[must_use]
    pub fn visible_nodes(&self) -> Vec<&TreeNode> {
        let mut out = Vec::new();
        let mut hidden_depth: Option<usize> = None;
        for node in &self.nodes {
            if let Some(hd) = hidden_depth {
                if node.depth > hd {
                    continue;
                }
                hidden_depth = None;
            }
            out.push(node);
            if node.is_dir && !node.expanded {
                hidden_depth = Some(node.depth);
            }
        }
        out
    }

    /// Toggles expansion for a directory node by `id`.
    pub fn toggle_expand(&mut self, id: &str) -> bool {
        if let Some(node) = self.nodes.iter_mut().find(|n| n.id == id && n.is_dir) {
            node.expanded = !node.expanded;
            true
        } else {
            false
        }
    }

    /// Marks `id` as the active selected node.
    pub fn select(&mut self, id: impl Into<String>) {
        self.selected_id = Some(id.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-4;

    fn assert_approx(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < EPS,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn thumb_metrics_hidden_when_content_fits_viewport() {
        let hidden = ScrollThumbMetrics {
            offset: 0.0,
            length: 0.0,
            visible: false,
        };
        let state = ScrollState::new();
        assert_eq!(state.thumb_metrics(200.0, 200.0, 180.0, 24.0), hidden);
        assert_eq!(state.thumb_metrics(200.0, 120.0, 180.0, 24.0), hidden);
    }

    #[test]
    fn thumb_metrics_hidden_for_zero_or_negative_dimensions() {
        let hidden = ScrollThumbMetrics {
            offset: 0.0,
            length: 0.0,
            visible: false,
        };
        let state = ScrollState { offset_y: 50.0 };
        assert_eq!(state.thumb_metrics(0.0, 500.0, 200.0, 24.0), hidden);
        assert_eq!(state.thumb_metrics(-10.0, 500.0, 200.0, 24.0), hidden);
        assert_eq!(state.thumb_metrics(100.0, 500.0, 0.0, 24.0), hidden);
        assert_eq!(state.thumb_metrics(100.0, 500.0, -50.0, 24.0), hidden);
        assert_eq!(state.thumb_metrics(100.0, 0.0, 200.0, 24.0), hidden);
        assert_eq!(state.thumb_metrics(100.0, -20.0, 200.0, 24.0), hidden);
    }

    #[test]
    fn thumb_metrics_tracks_top_middle_and_bottom_positions() {
        // viewport=100, content=400 (max_scroll=300), track=200 => length=50, travel=150
        let mut state = ScrollState::new();
        let top = state.thumb_metrics(100.0, 400.0, 200.0, 20.0);
        assert!(top.visible);
        assert_approx(top.length, 50.0);
        assert_approx(top.offset, 0.0);

        state.offset_y = 150.0;
        let mid = state.thumb_metrics(100.0, 400.0, 200.0, 20.0);
        assert!(mid.visible);
        assert_approx(mid.length, 50.0);
        assert_approx(mid.offset, 75.0);

        state.offset_y = 300.0;
        let bottom = state.thumb_metrics(100.0, 400.0, 200.0, 20.0);
        assert!(bottom.visible);
        assert_approx(bottom.length, 50.0);
        assert_approx(bottom.offset, 150.0);
    }

    #[test]
    fn thumb_metrics_clamps_to_min_thumb_and_track_len() {
        // Proportional length would be 10/1000 * 100 = 1.0, clamped up to min_thumb = 24.0.
        let state = ScrollState { offset_y: 990.0 };
        let m = state.thumb_metrics(10.0, 1000.0, 100.0, 24.0);
        assert!(m.visible);
        assert_approx(m.length, 24.0);
        assert_approx(m.offset, 76.0);

        // When min_thumb exceeds track_len, clamp thumb length to track_len with offset 0.
        let full = state.thumb_metrics(10.0, 1000.0, 20.0, 40.0);
        assert!(full.visible);
        assert_approx(full.length, 20.0);
        assert_approx(full.offset, 0.0);
    }

    #[test]
    fn thumb_metrics_clamps_out_of_range_scroll_offsets() {
        let neg = ScrollState { offset_y: -120.0 };
        let m_neg = neg.thumb_metrics(100.0, 400.0, 200.0, 20.0);
        assert!(m_neg.visible);
        assert_approx(m_neg.length, 50.0);
        assert_approx(m_neg.offset, 0.0);

        let over = ScrollState { offset_y: 999.0 };
        let m_over = over.thumb_metrics(100.0, 400.0, 200.0, 20.0);
        assert!(m_over.visible);
        assert_approx(m_over.length, 50.0);
        assert_approx(m_over.offset, 150.0);
    }
}
