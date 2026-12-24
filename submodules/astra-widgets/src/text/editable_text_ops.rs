//! Extended editing operations on [`EditableTextState`] addressing cross-framework
//! benchmark gaps (forward word delete, page navigation, Windows trailing-space word ops).

use super::editable_text::EditableTextState;
use super::unicode_text::{script_class, ScriptClass};

impl EditableTextState {
    /// Deletes from the cursor forward to the next word boundary (or removes active selection).
    ///
    /// Matches `Ctrl+Delete` semantics across Latin, CJK, and BiDi runs.
    pub fn delete_word_forward(&mut self) {
        if self.selected_range().is_some() {
            self.push_undo();
            self.delete_selection_inner();
            return;
        }
        if self.cursor >= self.text.len() {
            return;
        }
        self.push_undo();
        let target = self.word_boundary_right(self.cursor);
        self.text.replace_range(self.cursor..target, "");
    }

    /// Moves the cursor up by `page_lines` lines, clamping to line 1.
    pub fn page_up(&mut self, page_lines: usize, extend: bool) {
        let delta = page_lines.max(1).min(isize::MAX as usize) as isize;
        self.move_vertical(-delta, extend);
    }

    /// Moves the cursor down by `page_lines` lines, clamping to the last line.
    pub fn page_down(&mut self, page_lines: usize, extend: bool) {
        let delta = page_lines.max(1).min(isize::MAX as usize) as isize;
        self.move_vertical(delta, extend);
    }

    /// Moves the cursor to the next word boundary and skips any immediately following spaces
    /// (matching Windows `Ctrl+Right` behavior).
    pub fn move_word_right_windows(&mut self, extend: bool) {
        if extend && self.selection_anchor.is_none() {
            self.selection_anchor = Some(self.cursor);
        }
        let mut p = self.word_boundary_right(self.cursor);
        while p < self.text.len() {
            let Some(ch) = self.text[p..].chars().next() else {
                break;
            };
            if script_class(ch) != ScriptClass::Space || ch == '\n' {
                break;
            }
            p = self.next_char_boundary(p);
        }
        self.cursor = p;
        if !extend {
            self.selection_anchor = None;
        }
    }

    /// Selects the word surrounding the cursor including immediately following horizontal
    /// spaces (matching Windows double-click selection behavior).
    pub fn select_word_double_click_windows(&mut self) {
        let start = self.word_boundary_left(self.cursor);
        let mut end = self.word_boundary_right(self.cursor);
        while end < self.text.len() {
            let Some(ch) = self.text[end..].chars().next() else {
                break;
            };
            if script_class(ch) != ScriptClass::Space || ch == '\n' {
                break;
            }
            end = self.next_char_boundary(end);
        }
        if start < end {
            self.selection_anchor = Some(start);
            self.cursor = end;
        } else {
            self.selection_anchor = None;
        }
    }
}
