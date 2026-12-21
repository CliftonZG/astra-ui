//! Structured text-editing events and shaped caret hit-testing for `TextField` widgets.

use astra_text::{FontStyle, TextEngine};
use astra_widgets::EditableTextState;

/// Platform-agnostic text editing event dispatched to the focused `TextField`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextInputEvent {
    Insert(String),
    Backspace,
    DeleteForward,
    MoveLeft { extend: bool },
    MoveRight { extend: bool },
    MoveWordLeft { extend: bool },
    MoveWordRight { extend: bool },
    SelectAll,
    Undo,
    Redo,
    ImePreedit(Option<String>),
    ImeCommit(String),
}

/// Applies `event` to `state`. Returns `true` if the visual state may have changed.
pub fn apply_text_event(state: &mut EditableTextState, event: TextInputEvent) -> bool {
    match event {
        TextInputEvent::Insert(s) => {
            if s.is_empty() && state.selected_range().is_none() {
                return false;
            }
            state.insert_text(&s);
            true
        }
        TextInputEvent::Backspace => {
            let before = (state.text.len(), state.cursor, state.selected_range());
            state.backspace();
            before != (state.text.len(), state.cursor, state.selected_range())
        }
        TextInputEvent::DeleteForward => {
            let before = (state.text.len(), state.cursor, state.selected_range());
            state.delete_forward();
            before != (state.text.len(), state.cursor, state.selected_range())
        }
        TextInputEvent::MoveLeft { extend } => {
            let before = (state.cursor, state.selection_anchor);
            state.move_left(extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::MoveRight { extend } => {
            let before = (state.cursor, state.selection_anchor);
            state.move_right(extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::MoveWordLeft { extend } => {
            let before = (state.cursor, state.selection_anchor);
            state.move_word_left(extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::MoveWordRight { extend } => {
            let before = (state.cursor, state.selection_anchor);
            state.move_word_right(extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::SelectAll => {
            let before = (state.cursor, state.selection_anchor);
            state.select_all();
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::Undo => state.undo(),
        TextInputEvent::Redo => state.redo(),
        TextInputEvent::ImePreedit(preedit) => {
            let before = state.ime_preedit.clone();
            state.set_preedit(preedit);
            before != state.ime_preedit
        }
        TextInputEvent::ImeCommit(text) => {
            state.commit_ime(&text);
            true
        }
    }
}

/// Maps a local horizontal offset `local_x` inside a single-line text field to the nearest
/// UTF-8 byte boundary using real shaped glyph widths from `text_engine`.
#[must_use]
pub fn byte_index_at_x(
    text: &str,
    local_x: f32,
    font_size: f32,
    style: FontStyle,
    text_engine: &mut TextEngine,
) -> usize {
    if text.is_empty() || local_x <= 0.0 {
        return 0;
    }
    let mut prev_w = 0.0_f32;
    let mut prev_idx = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        let next_idx = byte_idx + ch.len_utf8();
        let next_w = text_engine.measure_width(&text[..next_idx], style, font_size);
        let mid = (prev_w + next_w) * 0.5;
        if local_x < mid {
            return prev_idx;
        }
        prev_w = next_w;
        prev_idx = next_idx;
    }
    text.len()
}
