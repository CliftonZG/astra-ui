//! Maps normalized keyboard events to [`TextInputEvent`]s under a [`TextInputPolicy`].
//!
//! Split out of the dispatch loop in [`crate::events`] so each file stays focused and within the
//! workspace's per-file size limit.

use crate::events::KeyMods;
use crate::text_input::TextInputEvent;

pub(crate) fn map_key_to_text_event(key: &str, mods: KeyMods) -> Option<TextInputEvent> {
    map_key_to_text_event_with_policy(key, mods, &crate::text_input::TextInputPolicy::default())
}

/// Maps a keyboard event to a [`TextInputEvent`] honoring [`crate::text_input::TextInputPolicy`]
/// overrides and disable toggles.
pub fn map_key_to_text_event_with_policy(
    key: &str,
    mods: KeyMods,
    policy: &crate::text_input::TextInputPolicy,
) -> Option<TextInputEvent> {
    if mods.primary && key.eq_ignore_ascii_case("a") {
        return Some(TextInputEvent::SelectAll);
    }
    if mods.primary && key.eq_ignore_ascii_case("z") && mods.shift {
        return policy.enable_undo_redo.then_some(TextInputEvent::Redo);
    }
    if mods.primary && key.eq_ignore_ascii_case("z") {
        return policy.enable_undo_redo.then_some(TextInputEvent::Undo);
    }
    match key {
        "Backspace" if mods.alt && policy.alt_backspace_undo => {
            policy.enable_undo_redo.then_some(TextInputEvent::Undo)
        }
        "Backspace" if mods.alt => (policy.enable_text_edit && policy.enable_delete_word)
            .then_some(TextInputEvent::DeleteWordBackward),
        "Backspace" => policy.enable_text_edit.then_some(TextInputEvent::Backspace),
        "Delete" if mods.primary || mods.alt => (policy.enable_text_edit
            && policy.enable_delete_word)
            .then_some(TextInputEvent::DeleteWordForward),
        "Delete" => policy
            .enable_text_edit
            .then_some(TextInputEvent::DeleteForward),
        "PageUp" => policy
            .enable_page_navigation
            .then_some(TextInputEvent::PageUp {
                lines: policy.page_step_lines.max(1),
                extend: mods.shift,
            }),
        "PageDown" => policy
            .enable_page_navigation
            .then_some(TextInputEvent::PageDown {
                lines: policy.page_step_lines.max(1),
                extend: mods.shift,
            }),
        "Home" if mods.primary => Some(TextInputEvent::MoveDocStart { extend: mods.shift }),
        "End" if mods.primary => Some(TextInputEvent::MoveDocEnd { extend: mods.shift }),
        "Home" => Some(TextInputEvent::MoveLineStart { extend: mods.shift }),
        "End" => Some(TextInputEvent::MoveLineEnd { extend: mods.shift }),
        "ArrowLeft" if mods.primary => Some(TextInputEvent::MoveLineStart { extend: mods.shift }),
        "ArrowRight" if mods.primary => Some(TextInputEvent::MoveLineEnd { extend: mods.shift }),
        "ArrowLeft" if mods.alt => policy
            .enable_word_navigation
            .then_some(TextInputEvent::MoveWordLeft { extend: mods.shift }),
        "ArrowRight" if mods.alt => policy
            .enable_word_navigation
            .then_some(TextInputEvent::MoveWordRight { extend: mods.shift }),
        "ArrowLeft" => Some(TextInputEvent::MoveLeft { extend: mods.shift }),
        "ArrowRight" => Some(TextInputEvent::MoveRight { extend: mods.shift }),
        "ArrowUp" if mods.primary => Some(TextInputEvent::MoveDocStart { extend: mods.shift }),
        "ArrowDown" if mods.primary => Some(TextInputEvent::MoveDocEnd { extend: mods.shift }),
        "ArrowUp" => Some(TextInputEvent::MoveUp { extend: mods.shift }),
        "ArrowDown" => Some(TextInputEvent::MoveDown { extend: mods.shift }),
        "Space" | " " => policy
            .enable_text_edit
            .then(|| TextInputEvent::Insert(" ".into())),
        s if !mods.primary && s.chars().count() == 1 => policy
            .enable_text_edit
            .then(|| TextInputEvent::Insert(s.to_string())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_input::TextInputPolicy;

    #[test]
    fn key_mapper_honors_policy_overrides_and_disables() {
        let def = TextInputPolicy::default();
        assert_eq!(
            map_key_to_text_event_with_policy(
                "Delete",
                KeyMods {
                    primary: true,
                    ..Default::default()
                },
                &def
            ),
            Some(TextInputEvent::DeleteWordForward),
        );
        assert_eq!(
            map_key_to_text_event_with_policy(
                "PageDown",
                KeyMods {
                    shift: true,
                    ..Default::default()
                },
                &def
            ),
            Some(TextInputEvent::PageDown {
                lines: 10,
                extend: true
            }),
        );
        assert_eq!(
            map_key_to_text_event_with_policy(
                "Backspace",
                KeyMods {
                    alt: true,
                    ..Default::default()
                },
                &def
            ),
            Some(TextInputEvent::DeleteWordBackward),
        );

        let alt_undo = TextInputPolicy {
            alt_backspace_undo: true,
            page_step_lines: 20,
            ..def
        };
        assert_eq!(
            map_key_to_text_event_with_policy(
                "Backspace",
                KeyMods {
                    alt: true,
                    ..Default::default()
                },
                &alt_undo
            ),
            Some(TextInputEvent::Undo),
        );
        assert_eq!(
            map_key_to_text_event_with_policy("PageUp", KeyMods::default(), &alt_undo),
            Some(TextInputEvent::PageUp {
                lines: 20,
                extend: false
            }),
        );

        let disabled = TextInputPolicy::disabled();
        assert_eq!(
            map_key_to_text_event_with_policy(
                "Delete",
                KeyMods {
                    primary: true,
                    ..Default::default()
                },
                &disabled
            ),
            None
        );
        assert_eq!(
            map_key_to_text_event_with_policy("PageDown", KeyMods::default(), &disabled),
            None
        );
        assert_eq!(
            map_key_to_text_event_with_policy(
                "z",
                KeyMods {
                    primary: true,
                    shift: true,
                    ..Default::default()
                },
                &disabled
            ),
            None
        );
    }
}
