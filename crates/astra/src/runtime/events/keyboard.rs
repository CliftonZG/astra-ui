//! Keyboard navigation and text editing for the focused control.

use super::{EventOutcome, KeyMods};
use crate::text_input::{field_cursor_at_x, TextInputEvent};
use crate::text_keymap::map_key_to_text_event;
use crate::AstraApp;

impl AstraApp {
    pub(super) fn dispatch_key_down(&mut self, key: &str, mods: KeyMods) -> EventOutcome {
        self.interaction.shift_held = mods.shift;
        if let Some(out) = self.dispatch_overlay_key_down(key, mods) {
            return out;
        }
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
            if self.interaction.dragging_slider.take().is_some() {
                return EventOutcome {
                    handled: true,
                    ..Default::default()
                };
            }
            if let Some(outcome) = self.cancel_scrollbar_drag() {
                return outcome;
            }
            if let Some(outcome) = self.cancel_control_drag() {
                return outcome;
            }
            if let Some(outcome) = self.cancel_split_drag() {
                return outcome;
            }
            if let Some(outcome) = self.cancel_tab_drag() {
                return outcome;
            }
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
            if !self.node_enabled(fid) {
                return EventOutcome::default();
            }
            if self.is_split_divider_node(fid) {
                if let Some(outcome) = self.handle_split_divider_key(fid, key) {
                    return outcome;
                }
            }
            if mods.primary && self.is_dock_tab(fid) {
                if let Some(outcome) = self.handle_dock_tab_key(fid, key, mods.shift, mods.alt) {
                    return outcome;
                }
            }
            if !mods.primary && !mods.alt {
                if let Some(outcome) = self.adjust_slider(fid, key) {
                    return outcome;
                }
                if let Some(outcome) = self.handle_control_key_down(fid, key) {
                    return outcome;
                }
                if let Some(outcome) = self.handle_tab_roving_key(fid, key) {
                    return outcome;
                }
            }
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
                // Enter in a SINGLE-LINE field submits: if the field declared `on_text_submit`,
                // dispatch its handler with the current text. A multiline editor is handled above
                // (Enter inserts a newline), so this only fires for single-line fields.
                if !mods.primary && key.eq_ignore_ascii_case("Enter") {
                    if let Some(action) = self
                        .nodes
                        .get(&fid)
                        .and_then(|n| n.modifiers.on_click.clone())
                        .filter(|a| astra_widgets::is_text_action(a))
                    {
                        let value = self.text_field_value(fid).unwrap_or_default().to_owned();
                        if !self.callbacks.invoke_text(&action, &value) {
                            astra_widgets::invoke_text_handler(&action, &value);
                        }
                        return EventOutcome {
                            action: Some(action),
                            needs_redraw: true,
                            handled: true,
                        };
                    }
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
                let action = self.resolve_activation(fid);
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

    pub(super) fn drag_select_text(&mut self, id: u64, x: f32) -> bool {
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
                self.publish_field_edit(fid);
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
        self.semantics.set_focused(next);
        if let Some(id) = prev {
            self.render.mark_paint_dirty(id);
        }
        if let Some(id) = next {
            self.render.mark_paint_dirty(id);
        }
    }

    pub(crate) fn is_text_field_node(&self, id: u64) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|n| n.typed_kind().is_text_input())
    }

    fn is_text_editor_node(&self, id: u64) -> bool {
        self.nodes.get(&id).is_some_and(|n| {
            matches!(
                n.typed_kind(),
                astra_widgets::WidgetKind::TextEditor | astra_widgets::WidgetKind::TextArea
            )
        })
    }
}
