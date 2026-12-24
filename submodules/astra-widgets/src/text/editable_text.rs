//! Universal editable UTF-8 text buffer with selection, word/line navigation, IME preedit,
//! and bounded undo/redo history. Suitable for forms, chat composers, notes, and code editors.

use crate::unicode_text::{
    adjust_next_regional_indicator, adjust_prev_regional_indicator, is_combining_or_extender,
    script_class, ScriptClass,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

const MAX_UNDO_STEPS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Snapshot {
    text: String,
    cursor: usize,
    selection_anchor: Option<usize>,
}

/// Universal editable text state with selection range, IME composition, and undo/redo history.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EditableTextState {
    pub text: String,
    pub cursor: usize,
    pub selection_anchor: Option<usize>,
    pub ime_preedit: Option<String>,
    #[serde(skip)]
    undo_stack: VecDeque<Snapshot>,
    #[serde(skip)]
    redo_stack: VecDeque<Snapshot>,
}

impl EditableTextState {
    /// Creates a new buffer initialized with `initial` and cursor at the end.
    #[must_use]
    pub fn new(initial: impl Into<String>) -> Self {
        let text = initial.into();
        let cursor = text.len();
        Self {
            text,
            cursor,
            selection_anchor: None,
            ime_preedit: None,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
        }
    }

    /// Returns the sorted byte range `(start, end)` if a non-empty selection exists.
    #[must_use]
    pub fn selected_range(&self) -> Option<(usize, usize)> {
        let anchor = self.selection_anchor?;
        if anchor == self.cursor {
            return None;
        }
        let a = anchor.min(self.text.len());
        let b = self.cursor.min(self.text.len());
        if a <= b {
            Some((a, b))
        } else {
            Some((b, a))
        }
    }

    /// Returns the currently selected UTF-8 slice, if any.
    #[must_use]
    pub fn selected_text(&self) -> Option<&str> {
        let (start, end) = self.selected_range()?;
        self.text.get(start..end)
    }

    /// Selects the entire buffer.
    pub fn select_all(&mut self) {
        self.selection_anchor = Some(0);
        self.cursor = self.text.len();
    }

    /// Clears the active selection without moving the cursor.
    pub fn clear_selection(&mut self) {
        self.selection_anchor = None;
    }

    /// Selects the word surrounding the cursor (double-click behavior).
    pub fn select_word_at_cursor(&mut self) {
        let start = self.word_boundary_left(self.cursor);
        let end = self.word_boundary_right(self.cursor);
        if start < end {
            self.selection_anchor = Some(start);
            self.cursor = end;
        } else {
            self.selection_anchor = None;
        }
    }

    /// Selects the full line containing the cursor (triple-click behavior).
    pub fn select_line_at_cursor(&mut self) {
        let c = self.cursor.min(self.text.len());
        let start = self.text[..c].rfind('\n').map_or(0, |i| i + 1);
        let mut end = self.text[c..].find('\n').map_or(self.text.len(), |i| c + i);
        if end > start && self.text.as_bytes()[end - 1] == b'\r' {
            end -= 1;
        }
        self.selection_anchor = Some(start);
        self.cursor = end;
    }

    /// Moves the cursor one Unicode scalar left, optionally extending the selection.
    pub fn move_left(&mut self, extend: bool) {
        if !extend {
            if let Some((start, _)) = self.selected_range() {
                self.cursor = start;
                self.selection_anchor = None;
                return;
            }
        } else if self.selection_anchor.is_none() {
            self.selection_anchor = Some(self.cursor);
        }
        self.cursor = self.prev_char_boundary(self.cursor);
        if !extend {
            self.selection_anchor = None;
        }
    }

    /// Moves the cursor one Unicode scalar right, optionally extending the selection.
    pub fn move_right(&mut self, extend: bool) {
        if !extend {
            if let Some((_, end)) = self.selected_range() {
                self.cursor = end;
                self.selection_anchor = None;
                return;
            }
        } else if self.selection_anchor.is_none() {
            self.selection_anchor = Some(self.cursor);
        }
        self.cursor = self.next_char_boundary(self.cursor);
        if !extend {
            self.selection_anchor = None;
        }
    }

    /// Moves the cursor to the previous word boundary, optionally extending the selection.
    pub fn move_word_left(&mut self, extend: bool) {
        if extend && self.selection_anchor.is_none() {
            self.selection_anchor = Some(self.cursor);
        }
        self.cursor = self.word_boundary_left(self.cursor);
        if !extend {
            self.selection_anchor = None;
        }
    }

    /// Moves the cursor to the next word boundary, optionally extending the selection.
    pub fn move_word_right(&mut self, extend: bool) {
        if extend && self.selection_anchor.is_none() {
            self.selection_anchor = Some(self.cursor);
        }
        self.cursor = self.word_boundary_right(self.cursor);
        if !extend {
            self.selection_anchor = None;
        }
    }

    /// Moves the cursor to the start of the current line, optionally extending the selection.
    pub fn move_line_start(&mut self, extend: bool) {
        if extend && self.selection_anchor.is_none() {
            self.selection_anchor = Some(self.cursor);
        }
        let c = self.cursor.min(self.text.len());
        self.cursor = self.text[..c].rfind('\n').map_or(0, |i| i + 1);
        if !extend {
            self.selection_anchor = None;
        }
    }

    /// Moves the cursor to the end of the current line, optionally extending the selection.
    pub fn move_line_end(&mut self, extend: bool) {
        if extend && self.selection_anchor.is_none() {
            self.selection_anchor = Some(self.cursor);
        }
        let c = self.cursor.min(self.text.len());
        let mut end = self.text[c..].find('\n').map_or(self.text.len(), |i| c + i);
        if end > 0 && self.text.as_bytes()[end - 1] == b'\r' {
            end -= 1;
        }
        self.cursor = end;
        if !extend {
            self.selection_anchor = None;
        }
    }

    /// Moves the cursor up one line preserving character column, optionally extending selection.
    pub fn move_up(&mut self, extend: bool) {
        self.move_vertical(-1, extend);
    }

    /// Moves the cursor down one line preserving character column, optionally extending selection.
    pub fn move_down(&mut self, extend: bool) {
        self.move_vertical(1, extend);
    }

    /// Moves the cursor to the start of the document, optionally extending selection.
    pub fn move_doc_start(&mut self, extend: bool) {
        if extend && self.selection_anchor.is_none() {
            self.selection_anchor = Some(self.cursor);
        }
        self.cursor = 0;
        if !extend {
            self.selection_anchor = None;
        }
    }

    /// Moves the cursor to the end of the document, optionally extending selection.
    pub fn move_doc_end(&mut self, extend: bool) {
        if extend && self.selection_anchor.is_none() {
            self.selection_anchor = Some(self.cursor);
        }
        self.cursor = self.text.len();
        if !extend {
            self.selection_anchor = None;
        }
    }

    /// Deletes from the cursor back to the previous word boundary (or removes active selection).
    pub fn delete_word_backward(&mut self) {
        if self.selected_range().is_some() {
            self.push_undo();
            self.delete_selection_inner();
            return;
        }
        if self.cursor == 0 {
            return;
        }
        self.push_undo();
        let target = self.word_boundary_left(self.cursor);
        self.text.replace_range(target..self.cursor, "");
        self.cursor = target;
    }

    /// Removes and returns the selected text, recording an undo snapshot.
    pub fn cut_selection(&mut self) -> Option<String> {
        let (start, end) = self.selected_range()?;
        let cut = self.text[start..end].to_string();
        self.push_undo();
        self.delete_selection_inner();
        Some(cut)
    }

    pub(super) fn move_vertical(&mut self, delta: isize, extend: bool) {
        if extend && self.selection_anchor.is_none() {
            self.selection_anchor = Some(self.cursor);
        }
        let (line, col) = self.line_col();
        let target_line = if delta < 0 {
            line.saturating_sub((-delta) as usize).max(1)
        } else {
            line.saturating_add(delta as usize)
        };
        let target_col = col.saturating_sub(1);
        let mut cur_line = 1usize;
        let mut line_start = 0usize;
        for (idx, b) in self.text.bytes().enumerate() {
            if cur_line == target_line {
                break;
            }
            if b == b'\n' {
                cur_line += 1;
                line_start = idx + 1;
            }
        }
        let line_end = self.text[line_start..].find('\n').map_or(self.text.len(), |i| line_start + i);
        let line_slice = &self.text[line_start..line_end];
        let byte_offset = line_slice
            .char_indices()
            .nth(target_col)
            .map_or(line_slice.len(), |(i, _)| i);
        self.cursor = line_start + byte_offset;
        if !extend {
            self.selection_anchor = None;
        }
    }

    /// Inserts `s` at the cursor, replacing any active selection and recording an undo snapshot.
    pub fn insert_text(&mut self, s: &str) {
        if s.is_empty() && self.selected_range().is_none() {
            return;
        }
        self.push_undo();
        self.delete_selection_inner();
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
        self.ime_preedit = None;
    }

    /// Deletes the active selection or the character immediately before the cursor.
    pub fn backspace(&mut self) {
        if self.selected_range().is_some() {
            self.push_undo();
            self.delete_selection_inner();
            return;
        }
        if self.cursor == 0 {
            return;
        }
        self.push_undo();
        let prev = self.prev_char_boundary(self.cursor);
        self.text.replace_range(prev..self.cursor, "");
        self.cursor = prev;
    }

    /// Deletes the active selection or the grapheme cluster immediately after the cursor.
    pub fn delete_forward(&mut self) {
        if self.selected_range().is_some() {
            self.push_undo();
            self.delete_selection_inner();
            return;
        }
        if self.cursor >= self.text.len() {
            return;
        }
        self.push_undo();
        let next = self.next_char_boundary(self.cursor);
        self.text.replace_range(self.cursor..next, "");
    }

    /// Reverts the most recent edit. Returns `true` if state changed.
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop_back() else {
            return false;
        };
        let cur = self.snapshot();
        self.redo_stack.push_back(cur);
        self.restore(prev);
        true
    }

    /// Re-applies the most recently undone edit. Returns `true` if state changed.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop_back() else {
            return false;
        };
        let cur = self.snapshot();
        self.undo_stack.push_back(cur);
        self.restore(next);
        true
    }

    /// Updates active IME composition preedit text.
    pub fn set_preedit(&mut self, preedit: Option<String>) {
        self.ime_preedit = preedit.filter(|s| !s.is_empty());
    }

    /// Clears active IME preedit and commits `text` into the buffer.
    pub fn commit_ime(&mut self, text: &str) {
        self.ime_preedit = None;
        self.insert_text(text);
    }

    /// Returns 1-based `(line, column)` coordinates for the current cursor position.
    #[must_use]
    pub fn line_col(&self) -> (usize, usize) {
        let before = &self.text[..self.cursor.min(self.text.len())];
        let line = before.bytes().filter(|&b| b == b'\n').count() + 1;
        let col = before.rsplit('\n').next().map_or(1, |seg| seg.chars().count() + 1);
        (line, col)
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.clone(),
            cursor: self.cursor,
            selection_anchor: self.selection_anchor,
        }
    }

    fn restore(&mut self, snap: Snapshot) {
        self.text = snap.text;
        self.cursor = snap.cursor.min(self.text.len());
        self.selection_anchor = snap.selection_anchor.map(|a| a.min(self.text.len()));
        self.ime_preedit = None;
    }

    pub(super) fn push_undo(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO_STEPS {
            self.undo_stack.pop_front();
        }
        let snap = self.snapshot();
        self.undo_stack.push_back(snap);
        self.redo_stack.clear();
    }

    pub(super) fn delete_selection_inner(&mut self) {
        if let Some((start, end)) = self.selected_range() {
            self.text.replace_range(start..end, "");
            self.cursor = start;
            self.selection_anchor = None;
        }
    }

    fn prev_char_boundary(&self, pos: usize) -> usize {
        let mut p = pos.min(self.text.len());
        if p == 0 {
            return 0;
        }
        let ri = adjust_prev_regional_indicator(&self.text, p);
        if ri != p {
            return ri;
        }
        loop {
            let Some((idx, ch)) = self.text[..p].char_indices().next_back() else {
                return 0;
            };
            p = idx;
            // Treat CRLF (`\r\n`) as a single atomic line break.
            if ch == '\n' && p > 0 && self.text.as_bytes()[p - 1] == b'\r' {
                p -= 1;
                break;
            }
            if is_combining_or_extender(ch) && p > 0 {
                continue;
            }
            // If immediately preceded by a ZWJ, keep walking across the joined base glyph.
            if p > 0 && self.text[..p].ends_with('\u{200D}') {
                p -= '\u{200D}'.len_utf8();
                continue;
            }
            break;
        }
        p
    }

    pub(super) fn next_char_boundary(&self, pos: usize) -> usize {
        let len = self.text.len();
        let mut p = pos.min(len);
        if p >= len {
            return len;
        }
        let Some(first) = self.text[p..].chars().next() else {
            return len;
        };
        let ri_end = adjust_next_regional_indicator(&self.text, p, p + first.len_utf8());
        if ri_end != p + first.len_utf8() {
            return ri_end;
        }
        p += first.len_utf8();
        // Treat CRLF (`\r\n`) as a single atomic line break.
        if first == '\r' && p < len && self.text.as_bytes()[p] == b'\n' {
            return p + 1;
        }
        while p < len {
            let next = self.text[p..].chars().next().unwrap();
            if is_combining_or_extender(next) {
                p += next.len_utf8();
            } else if next == '\u{200D}' {
                p += next.len_utf8();
                if let Some(joined) = self.text[p..].chars().next() {
                    p += joined.len_utf8();
                }
            } else {
                break;
            }
        }
        p
    }

    pub(super) fn word_boundary_left(&self, pos: usize) -> usize {
        let mut p = pos.min(self.text.len());
        while p > 0 {
            let prev = self.prev_char_boundary(p);
            if self.text[prev..p].chars().next().is_some_and(|c| script_class(c) != ScriptClass::Space) {
                break;
            }
            p = prev;
        }
        let target_class = self.text[..p].chars().next_back().map(script_class);
        while p > 0 {
            let prev = self.prev_char_boundary(p);
            let cls = self.text[prev..p].chars().next().map(script_class);
            if cls != target_class {
                break;
            }
            p = prev;
        }
        p
    }

    pub(super) fn word_boundary_right(&self, pos: usize) -> usize {
        let mut p = pos.min(self.text.len());
        while p < self.text.len() {
            let ch = self.text[p..].chars().next().unwrap();
            if script_class(ch) != ScriptClass::Space {
                break;
            }
            p = self.next_char_boundary(p);
        }
        let target_class = self.text[p..].chars().next().map(script_class);
        while p < self.text.len() {
            let ch = self.text[p..].chars().next().unwrap();
            if Some(script_class(ch)) != target_class {
                break;
            }
            p = self.next_char_boundary(p);
        }
        p
    }
}

#[cfg(test)]
#[path = "editable_text_tests.rs"]
mod tests;
