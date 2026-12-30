use super::*;

#[test]
fn policy_can_disable_or_override_editing_actions() {
    let mut state = EditableTextState::new("alpha beta");
    state.cursor = 0;

    let disabled = TextInputPolicy::disabled();
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::DeleteWordForward,
        &disabled,
    ));
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::MoveWordRight { extend: false },
        &disabled,
    ));
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::Insert("x".into()),
        &disabled,
    ));
    assert_eq!(state.text, "alpha beta");
    assert_eq!(state.cursor, 0);

    let win = TextInputPolicy::windows_defaults();
    assert!(apply_text_event_with_policy(
        &mut state,
        TextInputEvent::MoveWordRight { extend: false },
        &win,
    ));
    assert_eq!(&state.text[state.cursor..], "beta");

    assert!(apply_text_event_with_policy(
        &mut state,
        TextInputEvent::DeleteWordForward,
        &win,
    ));
    assert_eq!(state.text, "alpha ");
}

#[test]
fn policy_page_nav_respects_toggle() {
    let mut state = EditableTextState::new("1\n2\n3\n4\n5");
    state.move_doc_start(false);

    let no_page = TextInputPolicy {
        enable_page_navigation: false,
        ..TextInputPolicy::default()
    };
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::PageDown {
            lines: 3,
            extend: false
        },
        &no_page,
    ));
    assert_eq!(state.line_col().0, 1);

    assert!(apply_text_event(
        &mut state,
        TextInputEvent::PageDown {
            lines: 3,
            extend: false
        },
    ));
    assert_eq!(state.line_col().0, 4);
}

#[test]
fn policy_read_only_allows_selection_and_navigation_but_blocks_mutation() {
    let mut state = EditableTextState::new("secret token");
    state.cursor = 0;
    let ro = TextInputPolicy::read_only();

    // Mutations and IME must be blocked.
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::Insert("X".into()),
        &ro
    ));
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::Backspace,
        &ro
    ));
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::DeleteForward,
        &ro
    ));
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::DeleteWordBackward,
        &ro
    ));
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::DeleteWordForward,
        &ro
    ));
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::Undo,
        &ro
    ));
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::Redo,
        &ro
    ));
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::ImeCommit("あ".into()),
        &ro
    ));
    assert_eq!(state.text, "secret token");

    // Navigation and selection must still work.
    assert!(apply_text_event_with_policy(
        &mut state,
        TextInputEvent::MoveWordRight { extend: true },
        &ro
    ));
    assert_eq!(state.selected_text(), Some("secret"));
    assert!(apply_text_event_with_policy(
        &mut state,
        TextInputEvent::SelectAll,
        &ro
    ));
    assert_eq!(state.selected_text(), Some("secret token"));
}

#[test]
fn policy_password_blocks_word_boundary_leaks_but_allows_typing() {
    let mut state = EditableTextState::new("hunter2 secret");
    state.cursor = 0;
    let pw = TextInputPolicy::password();

    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::MoveWordRight { extend: false },
        &pw
    ));
    assert!(!apply_text_event_with_policy(
        &mut state,
        TextInputEvent::DeleteWordForward,
        &pw
    ));
    assert_eq!(state.cursor, 0);
    assert_eq!(state.text, "hunter2 secret");

    assert!(apply_text_event_with_policy(
        &mut state,
        TextInputEvent::MoveRight { extend: false },
        &pw
    ));
    assert_eq!(state.cursor, 1);
    assert!(apply_text_event_with_policy(
        &mut state,
        TextInputEvent::Insert("!".into()),
        &pw
    ));
    assert_eq!(state.text, "h!unter2 secret");
}
