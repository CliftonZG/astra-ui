//! Single-entry-point event and keyboard focus loop for [`crate::AstraApp`].
//!
//! Routes pointer movement/clicks, axis-locked scrolls, `Tab`/`Shift+Tab` focus traversal,
//! `Enter`/`Space` activation, global [`astra_widgets::ShortcutRegistry`] bindings, and
//! focused `TextField` editing through one backend-agnostic [`AstraApp::dispatch_event`] API.

use crate::text_input::TextInputEvent;
use crate::AstraApp;
use astra_widgets::ScrollPhase;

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
    PointerMove { x: f32, y: f32 },
    PointerDown { x: f32, y: f32 },
    Scroll { x: f32, y: f32, dx: f32, dy: f32, phase: ScrollPhase },
    KeyDown { key: String, mods: KeyMods },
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
                let prev = self.hit_targets.hovered_id();
                let next = self.pointer_move(x, y);
                let changed = prev != next;
                EventOutcome { action: None, needs_redraw: changed, handled: next.is_some() }
            }
            UiEvent::PointerDown { x, y } => {
                let prev_focus = self.hit_targets.focused_id();
                let action = self.pointer_click(x, y);
                let focus_changed = self.hit_targets.focused_id() != prev_focus;
                let handled = action.is_some() || focus_changed;
                EventOutcome {
                    action,
                    needs_redraw: handled,
                    handled,
                }
            }
            UiEvent::Scroll { x, y, dx, dy, phase } => {
                let changed = self.handle_scroll(x, y, dx, dy, phase);
                EventOutcome { action: None, needs_redraw: changed, handled: changed }
            }
            UiEvent::Text(text_ev) => {
                let changed = self.handle_text_event(text_ev);
                EventOutcome { action: None, needs_redraw: changed, handled: changed }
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
                return EventOutcome { action: None, needs_redraw: true, handled: true };
            }
            return EventOutcome { action: None, needs_redraw: false, handled: false };
        }

        if let Some(bound) = self.shortcuts.resolve(key, mods.primary, mods.shift, mods.alt).cloned() {
            return EventOutcome { action: Some(bound), needs_redraw: true, handled: true };
        }

        if key.eq_ignore_ascii_case("Escape") {
            if let Some((prev, next)) = self.hit_targets.set_focus(None) {
                self.mark_focus_change_dirty(prev, next);
                return EventOutcome { action: None, needs_redraw: true, handled: true };
            }
            return EventOutcome::default();
        }

        if let Some(fid) = self.hit_targets.focused_id() {
            if self.is_text_field_node(fid) {
                if let Some(text_ev) = map_key_to_text_event(key, mods) {
                    let changed = self.handle_text_event(text_ev);
                    return EventOutcome { action: None, needs_redraw: changed, handled: true };
                }
            } else if key.eq_ignore_ascii_case("Enter") || key == " " || key.eq_ignore_ascii_case("Space") {
                let action = self.hit_targets.target_by_id(fid).and_then(|t| t.action.clone());
                if action.is_some() {
                    return EventOutcome { action, needs_redraw: true, handled: true };
                }
            }
        }

        EventOutcome::default()
    }

    fn mark_focus_change_dirty(&mut self, prev: Option<u64>, next: Option<u64>) {
        if let Some(id) = prev {
            self.render.mark_paint_dirty(id);
        }
        if let Some(id) = next {
            self.render.mark_paint_dirty(id);
        }
    }

    fn is_text_field_node(&self, id: u64) -> bool {
        self.nodes.get(&id).is_some_and(|n| n.kind == "TextField")
    }
}

fn map_key_to_text_event(key: &str, mods: KeyMods) -> Option<TextInputEvent> {
    if mods.primary && key.eq_ignore_ascii_case("a") {
        return Some(TextInputEvent::SelectAll);
    }
    if mods.primary && key.eq_ignore_ascii_case("z") && mods.shift {
        return Some(TextInputEvent::Redo);
    }
    if mods.primary && key.eq_ignore_ascii_case("z") {
        return Some(TextInputEvent::Undo);
    }
    match key {
        "Backspace" if mods.alt => Some(TextInputEvent::DeleteWordBackward),
        "Backspace" => Some(TextInputEvent::Backspace),
        "Delete" => Some(TextInputEvent::DeleteForward),
        "Home" if mods.primary => Some(TextInputEvent::MoveDocStart { extend: mods.shift }),
        "End" if mods.primary => Some(TextInputEvent::MoveDocEnd { extend: mods.shift }),
        "Home" => Some(TextInputEvent::MoveLineStart { extend: mods.shift }),
        "End" => Some(TextInputEvent::MoveLineEnd { extend: mods.shift }),
        "ArrowLeft" if mods.primary => Some(TextInputEvent::MoveLineStart { extend: mods.shift }),
        "ArrowRight" if mods.primary => Some(TextInputEvent::MoveLineEnd { extend: mods.shift }),
        "ArrowLeft" if mods.alt => Some(TextInputEvent::MoveWordLeft { extend: mods.shift }),
        "ArrowRight" if mods.alt => Some(TextInputEvent::MoveWordRight { extend: mods.shift }),
        "ArrowLeft" => Some(TextInputEvent::MoveLeft { extend: mods.shift }),
        "ArrowRight" => Some(TextInputEvent::MoveRight { extend: mods.shift }),
        "ArrowUp" if mods.primary => Some(TextInputEvent::MoveDocStart { extend: mods.shift }),
        "ArrowDown" if mods.primary => Some(TextInputEvent::MoveDocEnd { extend: mods.shift }),
        "ArrowUp" => Some(TextInputEvent::MoveUp { extend: mods.shift }),
        "ArrowDown" => Some(TextInputEvent::MoveDown { extend: mods.shift }),
        "Space" | " " => Some(TextInputEvent::Insert(" ".into())),
        s if !mods.primary && s.chars().count() == 1 => Some(TextInputEvent::Insert(s.to_string())),
        _ => None,
    }
}
