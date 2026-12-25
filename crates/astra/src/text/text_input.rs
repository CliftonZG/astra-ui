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
    DeleteWordForward,
    PageUp { lines: usize, extend: bool },
    PageDown { lines: usize, extend: bool },
    SelectAll,
    Undo,
    Redo,
    ImePreedit(Option<String>),
    ImeCommit(String),
}

/// Configurable policy controlling which text-editing actions are enabled or overridden.
///
/// Use [`TextInputPolicy::default`] for cross-platform defaults, [`TextInputPolicy::windows_defaults`]
/// for Windows word-skip semantics, or [`TextInputPolicy::disabled`] to suppress all built-in handling
/// and supply custom keybindings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextInputPolicy {
    pub enable_text_edit: bool,
    pub enable_word_navigation: bool,
    pub enable_delete_word: bool,
    pub enable_page_navigation: bool,
    pub windows_word_right_skip_spaces: bool,
    pub alt_backspace_undo: bool,
    pub page_step_lines: usize,
    pub enable_undo_redo: bool,
    pub enable_ime: bool,
}

impl Default for TextInputPolicy {
    fn default() -> Self {
        Self {
            enable_text_edit: true,
            enable_word_navigation: true,
            enable_delete_word: true,
            enable_page_navigation: true,
            windows_word_right_skip_spaces: false,
            alt_backspace_undo: false,
            page_step_lines: 10,
            enable_undo_redo: true,
            enable_ime: true,
        }
    }
}

impl TextInputPolicy {
    /// Enables Windows-style `Ctrl+Right` trailing-space skipping on top of defaults.
    #[must_use]
    pub fn windows_defaults() -> Self {
        Self {
            windows_word_right_skip_spaces: true,
            ..Self::default()
        }
    }

    /// Allows navigation and selection while blocking all mutations, undo/redo, and IME commits.
    #[must_use]
    pub fn read_only() -> Self {
        Self {
            enable_text_edit: false,
            enable_delete_word: false,
            enable_undo_redo: false,
            enable_ime: false,
            ..Self::default()
        }
    }

    /// Disables word-boundary navigation and word deletion so password word lengths aren't leaked.
    #[must_use]
    pub fn password() -> Self {
        Self {
            enable_word_navigation: false,
            enable_delete_word: false,
            ..Self::default()
        }
    }

    /// Disables every built-in text editing action (useful when a host overrides all bindings).
    #[must_use]
    pub fn disabled() -> Self {
        Self {
            enable_text_edit: false,
            enable_word_navigation: false,
            enable_delete_word: false,
            enable_page_navigation: false,
            windows_word_right_skip_spaces: false,
            alt_backspace_undo: false,
            page_step_lines: 0,
            enable_undo_redo: false,
            enable_ime: false,
        }
    }
}

/// Applies `event` to `state` using [`TextInputPolicy::default`].
/// Returns `true` if the visual state may have changed.
pub fn apply_text_event(state: &mut EditableTextState, event: TextInputEvent) -> bool {
    apply_text_event_with_policy(state, event, &TextInputPolicy::default())
}

/// Applies `event` to `state` respecting `policy` overrides and feature disables.
/// Returns `true` if the visual state may have changed.
pub fn apply_text_event_with_policy(
    state: &mut EditableTextState,
    event: TextInputEvent,
    policy: &TextInputPolicy,
) -> bool {
    match event {
        TextInputEvent::Insert(s) => {
            if !policy.enable_text_edit || (s.is_empty() && state.selected_range().is_none()) {
                return false;
            }
            state.insert_text(&s);
            true
        }
        TextInputEvent::Backspace => {
            if !policy.enable_text_edit {
                return false;
            }
            let before = (state.text.len(), state.cursor, state.selected_range());
            state.backspace();
            before != (state.text.len(), state.cursor, state.selected_range())
        }
        TextInputEvent::DeleteForward => {
            if !policy.enable_text_edit {
                return false;
            }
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
            if !policy.enable_word_navigation {
                return false;
            }
            let before = (state.cursor, state.selection_anchor);
            state.move_word_left(extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::MoveWordRight { extend } => {
            if !policy.enable_word_navigation {
                return false;
            }
            let before = (state.cursor, state.selection_anchor);
            if policy.windows_word_right_skip_spaces {
                state.move_word_right_windows(extend);
            } else {
                state.move_word_right(extend);
            }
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
            if !policy.enable_text_edit || !policy.enable_delete_word {
                return false;
            }
            let before = (state.text.len(), state.cursor, state.selected_range());
            state.delete_word_backward();
            before != (state.text.len(), state.cursor, state.selected_range())
        }
        TextInputEvent::DeleteWordForward => {
            if !policy.enable_text_edit || !policy.enable_delete_word {
                return false;
            }
            let before = (state.text.len(), state.cursor, state.selected_range());
            state.delete_word_forward();
            before != (state.text.len(), state.cursor, state.selected_range())
        }
        TextInputEvent::PageUp { lines, extend } => {
            if !policy.enable_page_navigation {
                return false;
            }
            let before = (state.cursor, state.selection_anchor);
            state.page_up(lines, extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::PageDown { lines, extend } => {
            if !policy.enable_page_navigation {
                return false;
            }
            let before = (state.cursor, state.selection_anchor);
            state.page_down(lines, extend);
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::SelectAll => {
            let before = (state.cursor, state.selection_anchor);
            state.select_all();
            before != (state.cursor, state.selection_anchor)
        }
        TextInputEvent::Undo => policy.enable_undo_redo && state.undo(),
        TextInputEvent::Redo => policy.enable_undo_redo && state.redo(),
        TextInputEvent::ImePreedit(preedit) => {
            if !policy.enable_ime {
                return false;
            }
            let before = state.ime_preedit.clone();
            state.set_preedit(preedit);
            before != state.ime_preedit
        }
        TextInputEvent::ImeCommit(text) => {
            if !policy.enable_ime {
                return false;
            }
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

#[cfg(test)]
mod tests {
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
}
