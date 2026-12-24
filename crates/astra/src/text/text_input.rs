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
    MoveLineStart { extend: bool },
    MoveLineEnd { extend: bool },
    MoveUp { extend: bool },
    MoveDown { extend: bool },
    MoveDocStart { extend: bool },
    MoveDocEnd { extend: bool },
    DeleteWordBackward,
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
        TextInputEvent::MoveLineStart { extend } => {
            let before = (state.cursor, state.selection_anchor);
            state.move_line_start(extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::MoveLineEnd { extend } => {
            let before = (state.cursor, state.selection_anchor);
            state.move_line_end(extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::MoveUp { extend } => {
            let before = (state.cursor, state.selection_anchor);
            state.move_up(extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::MoveDown { extend } => {
            let before = (state.cursor, state.selection_anchor);
            state.move_down(extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::MoveDocStart { extend } => {
            let before = (state.cursor, state.selection_anchor);
            state.move_doc_start(extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::MoveDocEnd { extend } => {
            let before = (state.cursor, state.selection_anchor);
            state.move_doc_end(extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::DeleteWordBackward => {
            let before = (state.text.len(), state.cursor, state.selected_range());
            state.delete_word_backward();
            before != (state.text.len(), state.cursor, state.selected_range())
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

/// Click and drag selection must use the same font and scroll offset as painting.
pub(crate) fn field_cursor_at_x(
    state: &EditableTextState,
    node: &astra_widgets::ViewNode,
    bounds: astra_style_layout::LayoutRect,
    x: f32,
    host_rtl: bool,
    engine: &mut TextEngine,
) -> usize {
    let modifiers = &node.modifiers;
    let size = modifiers.font_size.unwrap_or(14.0).max(8.0);
    let (style, _) = crate::text_layout::resolve_font_style(
        modifiers.font_family.as_deref(),
        modifiers.font_weight,
    );
    let inner_w = (bounds.width - 20.0).max(0.0);
    let explicit_rtl = crate::reconcile::parse_dir_override(modifiers.layout_direction);
    let has_rtl = astra_text::bidi::has_rtl(&state.text);
    let has_strong_char = state
        .text
        .chars()
        .any(|ch| astra_text::bidi::is_rtl_char(ch) || ch.is_alphabetic());
    let base_dir = match explicit_rtl {
        Some(true) => astra_text::bidi::TextDirection::Rtl,
        Some(false) => astra_text::bidi::TextDirection::Ltr,
        None if has_strong_char => astra_text::bidi::resolve_base_direction(&state.text),
        None if host_rtl => astra_text::bidi::TextDirection::Rtl,
        None => astra_text::bidi::TextDirection::Ltr,
    };
    if has_rtl || base_dir.is_rtl() {
        let total_w = engine.measure_width(&state.text, style, size);
        let line_x = if base_dir.is_rtl() {
            (bounds.x + 10.0 + inner_w - total_w).max(bounds.x + 10.0)
        } else {
            bounds.x + 10.0
        };
        return astra_text::bidi_caret::logical_index_at_visual_x(
            &state.text,
            x - line_x,
            base_dir,
            style,
            size,
            engine,
        );
    }
    let offset = field_offset(state, inner_w, size, style, engine);
    let local_x = x - bounds.x - 10.0 + offset;
    byte_index_at_x(&state.text, local_x, size, style, engine)
}

/// Keep a long single-line value's insertion point inside its clipped viewport.
/// Bidirectional fields use the separate visual caret geometry in the painter.
pub(crate) fn field_offset(
    state: &EditableTextState,
    width: f32,
    size: f32,
    style: FontStyle,
    engine: &mut TextEngine,
) -> f32 {
    if astra_text::bidi::has_rtl(&state.text) {
        return 0.0;
    }
    let cursor = state.cursor.min(state.text.len());
    let x = engine.measure_width(&state.text[..cursor], style, size);
    (x - (width - 3.0).max(0.0)).max(0.0)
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
