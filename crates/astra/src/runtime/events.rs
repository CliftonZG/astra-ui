//! Single-entry-point event and keyboard focus loop for [`crate::AstraApp`].
//!
//! Routes pointer movement/clicks, axis-locked scrolls, `Tab`/`Shift+Tab` focus traversal,
//! `Enter`/`Space` activation, global [`astra_widgets::ShortcutRegistry`] bindings, and
//! focused `TextField` editing through one backend-agnostic [`AstraApp::dispatch_event`] API.

use crate::text_input::{field_cursor_at_x, TextInputEvent};
use crate::AstraApp;
use astra_platform::ClipboardPort;
use astra_widgets::ScrollPhase;

/// In-memory [`ClipboardPort`] fallback used by default and in headless tests.
#[derive(Debug, Clone, Default)]
pub struct MemoryClipboard {
    content: Option<String>,
}

impl ClipboardPort for MemoryClipboard {
    fn read_text(&self) -> Option<String> {
        self.content.clone()
    }

    fn write_text(&mut self, text: &str) {
        self.content = Some(text.to_owned());
    }
}

/// Platform-independent modifier flags (`primary` = `Cmd` on macOS, `Ctrl` elsewhere).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyMods {
    pub primary: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Normalized input event accepted by [`AstraApp::dispatch_event`].
#[derive(Debug, Clone, PartialEq)]
pub enum UiEvent {
    PointerMove {
        x: f32,
        y: f32,
    },
    PointerDown {
        x: f32,
        y: f32,
    },
    PointerMultiClick {
        x: f32,
        y: f32,
        count: u8,
    },
    PointerUp,
    Scroll {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        phase: ScrollPhase,
    },
    KeyDown {
        key: String,
        mods: KeyMods,
    },
    Text(TextInputEvent),
}

/// Result returned by [`AstraApp::dispatch_event`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventOutcome {
    /// Action identifier from `on_click_id` or a matching [`astra_widgets::ShortcutRegistry`] entry.
    pub action: Option<String>,
    /// Whether retained state changed in a way that warrants scheduling a redraw.
    pub needs_redraw: bool,
    /// Whether the event was consumed by Astra's focus, shortcut, text, or pointer router.
    pub handled: bool,
}

impl AstraApp {
    /// Processes any normalized [`UiEvent`] through Astra's unified focus, shortcut, scroll,
    /// text-input, and pointer hit-test pipeline.
    pub fn dispatch_event(&mut self, event: UiEvent) -> EventOutcome {
        match event {
            UiEvent::PointerMove { x, y } => {
                if let Some(drag_id) = self.dragging_text_id {
                    let changed = self.drag_select_text(drag_id, x);
                    return EventOutcome {
                        action: None,
                        needs_redraw: changed,
                        handled: true,
                    };
                }
                let prev = self.hit_targets.hovered_id();
                let next = self.pointer_move(x, y);
                let changed = prev != next;
                EventOutcome {
                    action: None,
                    needs_redraw: changed,
                    handled: next.is_some(),
                }
            }
            UiEvent::PointerDown { x, y } => {
                if self.overlays.handle_outside_click(x, y) {
                    return EventOutcome {
                        action: None,
                        needs_redraw: true,
                        handled: true,
                    };
                }
                let prev_focus = self.hit_targets.focused_id();
                let action = self.pointer_click(x, y);
                self.dragging_text_id = self
                    .hit_targets
                    .focused_id()
                    .filter(|&id| self.is_text_field_node(id));
                let focus_changed = self.hit_targets.focused_id() != prev_focus;
                let handled = action.is_some() || focus_changed || self.dragging_text_id.is_some();
                EventOutcome {
                    action,
                    needs_redraw: handled,
                    handled,
                }
            }
            UiEvent::PointerMultiClick { x, y, count } => {
                let action = self.pointer_click(x, y);
                self.dragging_text_id = None;
                let mut selected = false;
                if let Some(fid) = self
                    .hit_targets
                    .focused_id()
                    .filter(|&id| self.is_text_field_node(id))
                {
                    let state = self.text_states.entry(fid).or_default();
                    if count == 2 {
                        state.select_word_at_cursor();
                        selected = true;
                    } else if count >= 3 {
                        state.select_line_at_cursor();
                        selected = true;
                    }
                    if selected {
                        self.render.mark_paint_dirty(fid);
                    }
                }
                EventOutcome {
                    action,
                    needs_redraw: true,
                    handled: selected || action_or_focus(self),
                }
            }
            UiEvent::PointerUp => {
                let was_dragging = self.dragging_text_id.take().is_some();
                EventOutcome {
                    action: None,
                    needs_redraw: false,
                    handled: was_dragging,
                }
            }
            UiEvent::Scroll {
                x,
                y,
                dx,
                dy,
                phase,
            } => {
                let changed = self.handle_scroll(x, y, dx, dy, phase);
                EventOutcome {
                    action: None,
                    needs_redraw: changed,
                    handled: changed,
                }
            }
            UiEvent::Text(text_ev) => {
                let changed = self.handle_text_event(text_ev);
                EventOutcome {
                    action: None,
                    needs_redraw: changed,
                    handled: changed,
                }
            }
            UiEvent::KeyDown { key, mods } => self.dispatch_key_down(&key, mods),
        }
    }

    fn dispatch_key_down(&mut self, key: &str, mods: KeyMods) -> EventOutcome {
        if key.eq_ignore_ascii_case("Tab") {
            let change = if mods.shift {
                self.hit_targets.focus_prev()
            } else {
                self.hit_targets.focus_next()
            };
            if let Some((prev, next)) = change {
                self.mark_focus_change_dirty(prev, next);
                return EventOutcome {
                    action: None,
                    needs_redraw: true,
                    handled: true,
                };
            }
            return EventOutcome {
                action: None,
                needs_redraw: false,
                handled: false,
            };
        }

        if let Some(bound) = self
            .shortcuts
            .resolve(key, mods.primary, mods.shift, mods.alt)
            .cloned()
        {
            return EventOutcome {
                action: Some(bound),
                needs_redraw: true,
                handled: true,
            };
        }

        if key.eq_ignore_ascii_case("Escape") {
            if self.overlays.handle_escape() {
                return EventOutcome {
                    action: None,
                    needs_redraw: true,
                    handled: true,
                };
            }
            if let Some((prev, next)) = self.hit_targets.set_focus(None) {
                self.mark_focus_change_dirty(prev, next);
                return EventOutcome {
                    action: None,
                    needs_redraw: true,
                    handled: true,
                };
            }
            return EventOutcome::default();
        }

        if let Some(fid) = self.hit_targets.focused_id() {
            if self.is_text_field_node(fid) {
                if mods.primary {
                    if let Some(outcome) = self.handle_text_clipboard_key(fid, key) {
                        return outcome;
                    }
                }
                if !mods.primary
                    && key.eq_ignore_ascii_case("Enter")
                    && self.is_text_editor_node(fid)
                {
                    let changed = self.handle_text_event(TextInputEvent::Insert("\n".into()));
                    return EventOutcome {
                        action: None,
                        needs_redraw: changed,
                        handled: true,
                    };
                }
                if let Some(text_ev) = map_key_to_text_event(key, mods) {
                    let changed = self.handle_text_event(text_ev);
                    return EventOutcome {
                        action: None,
                        needs_redraw: changed,
                        handled: true,
                    };
                }
            } else if key.eq_ignore_ascii_case("Enter")
                || key == " "
                || key.eq_ignore_ascii_case("Space")
            {
                let action = self
                    .hit_targets
                    .target_by_id(fid)
                    .and_then(|t| t.action.clone());
                if action.is_some() {
                    return EventOutcome {
                        action,
                        needs_redraw: true,
                        handled: true,
                    };
                }
            }
        }

        EventOutcome::default()
    }

    fn drag_select_text(&mut self, id: u64, x: f32) -> bool {
        let (Some(node), Some(lr)) = (self.nodes.get(&id), self.layout.rect(id)) else {
            return false;
        };
        let state = self.text_states.entry(id).or_default();
        let host_rtl = self.layout.effective_rtl(id);
        let next = field_cursor_at_x(state, node, lr, x, host_rtl, &mut self.text_engine);
        if next == state.cursor && state.selection_anchor.is_some() {
            return false;
        }
        if state.selection_anchor.is_none() {
            state.selection_anchor = Some(state.cursor);
        }
        state.cursor = next;
        self.render.mark_paint_dirty(id);
        true
    }

    fn handle_text_clipboard_key(&mut self, fid: u64, key: &str) -> Option<EventOutcome> {
        if key.eq_ignore_ascii_case("c") {
            let copied = self
                .text_states
                .get(&fid)
                .and_then(|s| s.selected_text().map(str::to_owned));
            if let Some(text) = copied {
                self.clipboard.write_text(&text);
            }
            return Some(EventOutcome {
                action: None,
                needs_redraw: false,
                handled: true,
            });
        }
        if key.eq_ignore_ascii_case("x") {
            let cut = self
                .text_states
                .get_mut(&fid)
                .and_then(|s| s.cut_selection());
            if let Some(text) = cut {
                self.clipboard.write_text(&text);
                self.render.mark_paint_dirty(fid);
                return Some(EventOutcome {
                    action: None,
                    needs_redraw: true,
                    handled: true,
                });
            }
            return Some(EventOutcome {
                action: None,
                needs_redraw: false,
                handled: true,
            });
        }
        if key.eq_ignore_ascii_case("v") {
            if let Some(pasted) = self.clipboard.read_text() {
                let changed = self.handle_text_event(TextInputEvent::Insert(pasted));
                return Some(EventOutcome {
                    action: None,
                    needs_redraw: changed,
                    handled: true,
                });
            }
            return Some(EventOutcome {
                action: None,
                needs_redraw: false,
                handled: true,
            });
        }
        None
    }

    pub(crate) fn mark_focus_change_dirty(&mut self, prev: Option<u64>, next: Option<u64>) {
        if let Some(id) = prev {
            self.render.mark_paint_dirty(id);
        }
        if let Some(id) = next {
            self.render.mark_paint_dirty(id);
        }
    }

    fn is_text_field_node(&self, id: u64) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|n| matches!(n.kind.as_str(), "TextField" | "TextEditor"))
    }

    fn is_text_editor_node(&self, id: u64) -> bool {
        self.nodes.get(&id).is_some_and(|n| n.kind == "TextEditor")
    }
}

fn action_or_focus(app: &AstraApp) -> bool {
    app.hit_targets.focused_id().is_some()
}

fn map_key_to_text_event(key: &str, mods: KeyMods) -> Option<TextInputEvent> {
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
        "Backspace" if mods.alt => {
            (policy.enable_text_edit && policy.enable_delete_word)
                .then_some(TextInputEvent::DeleteWordBackward)
        }
        "Backspace" => policy.enable_text_edit.then_some(TextInputEvent::Backspace),
        "Delete" if mods.primary || mods.alt => {
            (policy.enable_text_edit && policy.enable_delete_word)
                .then_some(TextInputEvent::DeleteWordForward)
        }
        "Delete" => policy.enable_text_edit.then_some(TextInputEvent::DeleteForward),
        "PageUp" => policy.enable_page_navigation.then_some(TextInputEvent::PageUp {
            lines: policy.page_step_lines.max(1),
            extend: mods.shift,
        }),
        "PageDown" => policy.enable_page_navigation.then_some(TextInputEvent::PageDown {
            lines: policy.page_step_lines.max(1),
            extend: mods.shift,
        }),
        "Home" if mods.primary => Some(TextInputEvent::MoveDocStart { extend: mods.shift }),
        "End" if mods.primary => Some(TextInputEvent::MoveDocEnd { extend: mods.shift }),
        "Home" => Some(TextInputEvent::MoveLineStart { extend: mods.shift }),
        "End" => Some(TextInputEvent::MoveLineEnd { extend: mods.shift }),
        "ArrowLeft" if mods.primary => Some(TextInputEvent::MoveLineStart { extend: mods.shift }),
        "ArrowRight" if mods.primary => Some(TextInputEvent::MoveLineEnd { extend: mods.shift }),
        "ArrowLeft" if mods.alt => {
            policy
                .enable_word_navigation
                .then_some(TextInputEvent::MoveWordLeft { extend: mods.shift })
        }
        "ArrowRight" if mods.alt => {
            policy
                .enable_word_navigation
                .then_some(TextInputEvent::MoveWordRight { extend: mods.shift })
        }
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
            map_key_to_text_event_with_policy("Delete", KeyMods { primary: true, ..Default::default() }, &def),
            Some(TextInputEvent::DeleteWordForward),
        );
        assert_eq!(
            map_key_to_text_event_with_policy("PageDown", KeyMods { shift: true, ..Default::default() }, &def),
            Some(TextInputEvent::PageDown { lines: 10, extend: true }),
        );
        assert_eq!(
            map_key_to_text_event_with_policy("Backspace", KeyMods { alt: true, ..Default::default() }, &def),
            Some(TextInputEvent::DeleteWordBackward),
        );

        let alt_undo = TextInputPolicy { alt_backspace_undo: true, page_step_lines: 20, ..def };
        assert_eq!(
            map_key_to_text_event_with_policy("Backspace", KeyMods { alt: true, ..Default::default() }, &alt_undo),
            Some(TextInputEvent::Undo),
        );
        assert_eq!(
            map_key_to_text_event_with_policy("PageUp", KeyMods::default(), &alt_undo),
            Some(TextInputEvent::PageUp { lines: 20, extend: false }),
        );

        let disabled = TextInputPolicy::disabled();
        assert_eq!(map_key_to_text_event_with_policy("Delete", KeyMods { primary: true, ..Default::default() }, &disabled), None);
        assert_eq!(map_key_to_text_event_with_policy("PageDown", KeyMods::default(), &disabled), None);
        assert_eq!(map_key_to_text_event_with_policy("z", KeyMods { primary: true, shift: true, ..Default::default() }, &disabled), None);
    }
}
