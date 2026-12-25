use super::*;

#[test]
fn selection_replace_and_undo_redo_roundtrip() {
    let mut ed = EditableTextState::new("hello world");
    ed.move_word_left(true);
    assert_eq!(ed.selected_text(), Some("world"));
    ed.insert_text("astra");
    assert_eq!(ed.text, "hello astra");
    assert!(ed.undo());
    assert_eq!(ed.text, "hello world");
    assert_eq!(ed.selected_text(), Some("world"));
    assert!(ed.redo());
    assert_eq!(ed.text, "hello astra");
    assert!(!ed.redo());
}

#[test]
fn word_line_select_and_ime_preedit_commit() {
    let mut ed = EditableTextState::new("line one\nhello_world!\nline three");
    ed.cursor = 12;
    ed.select_word_at_cursor();
    assert_eq!(ed.selected_text(), Some("hello_world"));
    ed.select_line_at_cursor();
    assert_eq!(ed.selected_text(), Some("hello_world!"));
    ed.set_preedit(Some("こん".into()));
    assert_eq!(ed.ime_preedit.as_deref(), Some("こん"));
    ed.commit_ime("こんにちは");
    assert_eq!(ed.ime_preedit, None);
    assert!(ed.text.contains("こんにちは"));
    assert_eq!(ed.line_col().0, 2);
}

#[test]
fn select_all_backspace_and_delete_forward() {
    let mut ed = EditableTextState::new("abc");
    ed.move_left(false);
    ed.delete_forward();
    assert_eq!(ed.text, "ab");
    ed.select_all();
    assert_eq!(ed.selected_text(), Some("ab"));
    ed.backspace();
    assert_eq!(ed.text, "");
    assert!(ed.undo());
    assert_eq!(ed.text, "ab");
}

#[test]
fn line_vertical_doc_navigation_cut_and_delete_word() {
    let mut ed = EditableTextState::new("alpha beta\ngamma delta\nomega");
    ed.cursor = 17; // middle of "gamma delta"
    ed.move_line_start(false);
    assert_eq!(ed.line_col(), (2, 1));
    ed.move_line_end(true);
    assert_eq!(ed.selected_text(), Some("gamma delta"));
    assert_eq!(ed.cut_selection().as_deref(), Some("gamma delta"));
    assert!(ed.undo());
    assert_eq!(ed.text, "alpha beta\ngamma delta\nomega");
    ed.clear_selection();
    ed.move_up(false);
    assert_eq!(ed.line_col().0, 1);
    ed.move_down(true);
    assert_eq!(ed.line_col().0, 2);
    assert!(ed.selected_text().is_some());
    ed.move_doc_end(false);
    assert_eq!(ed.cursor, ed.text.len());
    ed.delete_word_backward();
    assert_eq!(ed.text, "alpha beta\ngamma delta\n");
}

#[test]
fn japanese_and_arabic_grapheme_and_script_word_boundaries() {
    // Japanese NFD combining dakuten (か + \u{3099}) must step/delete as one cluster.
    let mut ja = EditableTextState::new("か\u{3099}世界");
    ja.move_doc_start(false);
    ja.move_right(false);
    assert_eq!(&ja.text[..ja.cursor], "か\u{3099}");
    ja.backspace();
    assert_eq!(ja.text, "世界");

    // Script-aware word select separates Hiragana from Kanji.
    let mut ja_mix = EditableTextState::new("こんにちは世界");
    ja_mix.cursor = 6; // inside Hiragana "こんにちは"
    ja_mix.select_word_at_cursor();
    assert_eq!(ja_mix.selected_text(), Some("こんにちは"));

    // Arabic base + tashkeel (مَ) must delete as a single grapheme cluster.
    let mut ar = EditableTextState::new("مَرحبا");
    ar.move_doc_start(false);
    ar.delete_forward();
    assert_eq!(ar.text, "رحبا");
}
