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

#[test]
fn delete_word_forward_removes_full_word_and_supports_undo() {
    let mut state = EditableTextState::new("שלום hello");
    let h_idx = state.text.find('h').expect("latin h");
    state.cursor = h_idx;
    state.delete_word_forward();
    assert_eq!(state.text, "שלום ");
    assert!(state.undo());
    assert_eq!(state.text, "שלום hello");
}

#[test]
fn page_up_and_page_down_move_by_page_and_clamp_bounds() {
    let content = (1..=10)
        .map(|i| format!("line{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut state = EditableTextState::new(content);
    state.move_doc_start(false);
    state.page_down(4, false);
    assert_eq!(state.line_col().0, 5);
    state.page_down(20, false);
    assert_eq!(state.line_col().0, 10);
    state.page_up(3, false);
    assert_eq!(state.line_col().0, 7);
    state.page_up(20, false);
    assert_eq!(state.line_col().0, 1);
}

#[test]
fn windows_ctrl_right_skips_trailing_space_and_double_click_includes_it() {
    let mut state = EditableTextState::new("alpha beta\ngamma");
    state.move_doc_start(false);
    state.move_word_right_windows(false);
    assert_eq!(&state.text[state.cursor..], "beta\ngamma");

    state.move_doc_start(false);
    state.move_right(false);
    state.select_word_double_click_windows();
    assert_eq!(state.selected_text(), Some("alpha "));
}

#[test]
fn crlf_line_endings_never_split_and_trim_cr_from_line_end() {
    let mut state = EditableTextState::new("alpha\r\nbeta\r\ngamma");
    state.move_doc_start(false);
    state.move_line_end(false);
    // Caret must sit BEFORE "\r\n", not between '\r' and '\n' or after '\r'.
    assert_eq!(
        state.cursor, 5,
        "move_line_end must stop before \\r in CRLF"
    );
    assert_eq!(state.line_col(), (1, 6));

    // Stepping right across "\r\n" must jump straight to 'b' on line 2 (atomic break).
    state.move_right(false);
    assert_eq!(
        state.cursor, 7,
        "move_right must jump across \\r\\n atomically"
    );
    assert_eq!(state.line_col(), (2, 1));

    // Stepping left from line 2 col 1 must jump straight back before "\r\n".
    state.move_left(false);
    assert_eq!(
        state.cursor, 5,
        "move_left must jump across \\r\\n atomically"
    );

    // Triple-click line selection must exclude trailing '\r'.
    state.select_line_at_cursor();
    assert_eq!(state.selected_text(), Some("alpha"));
}

#[test]
fn cancelling_ime_preedit_does_not_push_undo_entry() {
    let mut state = EditableTextState::new("hello");
    state.set_preedit(Some("かな".into()));
    state.set_preedit(None);
    assert_eq!(state.ime_preedit, None);
    assert_eq!(state.text, "hello");
    assert!(
        !state.undo(),
        "IME cancel must not create a spurious undo snapshot"
    );
}

#[test]
fn emoji_skin_tone_and_keycap_step_and_delete_atomically() {
    let mut keycap = EditableTextState::new("a1\u{FE0F}\u{20E3}b");
    keycap.move_doc_start(false);
    keycap.move_right(false);
    assert_eq!(keycap.cursor, 1);
    keycap.move_right(false);
    assert_eq!(
        keycap.cursor,
        keycap.text.len() - 1,
        "must jump over full keycap cluster"
    );
    keycap.backspace();
    assert_eq!(
        keycap.text, "ab",
        "backspace must remove entire keycap cluster"
    );

    let mut skin = EditableTextState::new("x👍🏽y");
    skin.move_doc_start(false);
    skin.move_right(false);
    skin.move_right(false);
    assert_eq!(
        skin.cursor,
        skin.text.len() - 1,
        "must jump over emoji + skin tone modifier"
    );
    skin.backspace();
    assert_eq!(
        skin.text, "xy",
        "backspace must remove emoji + skin tone modifier"
    );
}

#[test]
fn regional_indicator_flag_pair_steps_and_deletes_atomically() {
    let mut state = EditableTextState::new("a🇸🇬b");
    state.move_doc_start(false);
    state.move_right(false);
    assert_eq!(state.cursor, 1);
    state.move_right(false);
    assert_eq!(
        state.cursor,
        state.text.len() - 1,
        "must jump over full SG flag pair as one grapheme"
    );
    state.backspace();
    assert_eq!(state.text, "ab", "backspace must remove entire flag pair");

    let mut two_flags = EditableTextState::new("🇸🇬🇯🇵");
    two_flags.move_doc_start(false);
    two_flags.move_right(false);
    assert_eq!(
        two_flags.cursor,
        "🇸🇬".len(),
        "must stop between two adjacent flag pairs, not merge all 4 indicators"
    );
}
