//! Unit/integration tests derived from cross-framework text-editing benchmark edge cases.
//!
//! Covers pure buffer logic in `EditableTextState` (OS IME popups, Direct Manipulation,
//! ClearType, and UIA providers require platform-specific harnesses).

use astra_widgets::EditableTextState;

#[test]
fn newline_insertion_and_paste_preserve_exact_newline_count() {
    let mut state = EditableTextState::new("");
    state.insert_text("line1\n\nline3\n");
    assert_eq!(state.text.matches('\n').count(), 3);
    assert_eq!(state.line_col(), (4, 1));

    state.insert_text("a\nb\nc");
    assert_eq!(state.text.matches('\n').count(), 5);
    assert_eq!(state.line_col(), (6, 2));
}

#[test]
fn home_end_doc_bounds_and_vertical_navigation() {
    let mut state = EditableTextState::new("alpha\nbeta gamma\ndelta");
    state.move_doc_start(false);
    assert_eq!(state.cursor, 0);
    assert_eq!(state.line_col(), (1, 1));

    state.move_line_end(false);
    assert_eq!(state.line_col(), (1, 6));

    state.move_down(false);
    assert_eq!(state.line_col(), (2, 6));

    state.move_doc_end(false);
    assert_eq!(state.cursor, state.text.len());
    assert_eq!(state.line_col(), (3, 6));

    state.move_up(false);
    assert_eq!(state.line_col(), (2, 6));

    state.move_line_start(false);
    assert_eq!(state.line_col(), (2, 1));
}

#[test]
fn undo_redo_and_cut_selection_roundtrip() {
    let mut state = EditableTextState::new("hello world");
    state.select_word_at_cursor();
    assert_eq!(state.selected_text(), Some("world"));

    let cut = state.cut_selection();
    assert_eq!(cut.as_deref(), Some("world"));
    assert_eq!(state.text, "hello ");

    assert!(state.undo());
    assert_eq!(state.text, "hello world");

    assert!(state.redo());
    assert_eq!(state.text, "hello ");
}

#[test]
fn korean_word_selection_selects_full_hangul_word_not_single_syllable() {
    let mut state = EditableTextState::new("안녕하세요 세계");
    state.move_doc_start(false);
    state.move_right(false);
    state.select_word_at_cursor();
    assert_eq!(state.selected_text(), Some("안녕하세요"));
}

#[test]
fn japanese_ime_preedit_and_commit_stay_at_insertion_point() {
    let mut state = EditableTextState::new("前後");
    state.move_doc_start(false);
    state.move_right(false);
    let insert_pos = state.cursor;

    state.set_preedit(Some("かな".into()));
    assert_eq!(state.ime_preedit.as_deref(), Some("かな"));
    assert_eq!(state.cursor, insert_pos);

    // Updating preedit must not move insertion point or mutate committed text.
    state.set_preedit(Some("仮名".into()));
    assert_eq!(state.text, "前後");
    assert_eq!(state.cursor, insert_pos);

    state.commit_ime("仮名");
    assert_eq!(state.ime_preedit, None);
    assert_eq!(state.text, "前仮名後");
}

#[test]
fn shift_right_extends_selection_across_mixed_direction_lines() {
    let mut state = EditableTextState::new("ab\nשלום\ncd");
    state.move_doc_start(false);
    while state.cursor < state.text.len() {
        state.move_right(true);
    }
    assert_eq!(state.selected_text(), Some("ab\nשלום\ncd"));
}
