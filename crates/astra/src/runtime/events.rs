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

/// Mouse button identifier for button-aware pointer events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PointerButton {
    #[default]
    Primary,
    Secondary,
    Middle,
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
    /// Button-aware pointer press with multi-click streak (`1` = single, `2` = double, `3` = triple).
    PointerButtonDown {
        x: f32,
        y: f32,
        button: PointerButton,
        click_count: u8,
    },
    PointerUp,
    /// Button-aware pointer release.
    PointerButtonUp {
        button: PointerButton,
    },
    Scroll {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        phase: ScrollPhase,
    },
    /// Secondary (right) button press, for context menus.
    PointerSecondary {
        x: f32,
        y: f32,
    },
    /// Multi-touch contact began for `id`. Multiple contacts stay independent so two-thumb
    /// typing and chording work without clobbering each other.
    TouchDown {
        id: u64,
        x: f32,
        y: f32,
    },
    /// Multi-touch contact moved for `id`.
    TouchMove {
        id: u64,
        x: f32,
        y: f32,
    },
    /// Multi-touch contact ended for `id`.
    TouchUp {
        id: u64,
        x: f32,
        y: f32,
    },
    /// Multi-touch contact cancelled by the OS (no release action is committed).
    TouchCancel {
        id: u64,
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
                if let Some((_, ref name, rect, ref mut lx, ref mut ly)) =
                    self.interaction.dragging_canvas
                {
                    let dx = x - *lx;
                    let dy = y - *ly;
                    *lx = x;
                    *ly = y;
                    let handled = crate::ui_widgets::canvas_paint::dispatch_canvas_pointer(
                        name,
                        crate::ui_widgets::canvas_paint::CanvasPointerEvent::Drag {
                            x: x - rect.x,
                            y: y - rect.y,
                            dx,
                            dy,
                            rect,
                        },
                    );
                    return EventOutcome {
                        action: None,
                        needs_redraw: handled,
                        handled,
                    };
                }
                if self.dragging_scrollbar.is_some() {
                    let changed = self.drag_scrollbar(x, y);
                    return EventOutcome {
                        action: None,
                        needs_redraw: changed,
                        handled: true,
                    };
                }
                if self.interaction.dragging_split_id.is_some() {
                    let (changed, action) = self.drag_split(x, y);
                    return EventOutcome {
                        action,
                        needs_redraw: changed,
                        handled: true,
                    };
                }
                if self.interaction.dragging_control.is_some() {
                    let (changed, action) = self.drag_control(x, y);
                    return EventOutcome {
                        action,
                        needs_redraw: changed,
                        handled: true,
                    };
                }
                if self.interaction.dragging_tab.is_some() {
                    let changed = self.drag_tab(x, y);
                    return EventOutcome {
                        action: None,
                        needs_redraw: changed,
                        handled: true,
                    };
                }
                if let Some(drag_id) = self.interaction.dragging_text_id {
                    let changed = self.drag_select_text(drag_id, x);
                    return EventOutcome {
                        action: None,
                        needs_redraw: changed,
                        handled: true,
                    };
                }
                let sb_changed = self.update_scrollbar_hover(x, y);
                let prev = self.hit_targets.hovered_id();
                let next = self.pointer_move(x, y);
                let changed = prev != next || sb_changed;
                EventOutcome {
                    action: None,
                    needs_redraw: changed,
                    handled: next.is_some() || sb_changed || self.hovered_scrollbar.is_some(),
                }
            }
            UiEvent::PointerDown { x, y } => {
                if let Some(out) = self.dispatch_overlay_pointer_down(x, y, PointerButton::Primary) {
                    return out;
                }
                if let Some(out) = self.begin_scrollbar_drag(x, y) {
                    return out;
                }
                if let Some(target) = self.hit_targets.hit_test(x, y).cloned() {
                    if let Some(node) = self.nodes.get(&target.id) {
                        if node.typed_kind() == astra_widgets::WidgetKind::Canvas
                            && node.label.as_deref().is_some_and(
                                crate::ui_widgets::canvas_paint::has_canvas_pointer_handler,
                            )
                        {
                            let name = node.label.as_deref().unwrap_or_default().to_owned();
                            let rect = target.rect;
                            let handled = crate::ui_widgets::canvas_paint::dispatch_canvas_pointer(
                                &name,
                                crate::ui_widgets::canvas_paint::CanvasPointerEvent::Down {
                                    x: x - rect.x,
                                    y: y - rect.y,
                                    rect,
                                },
                            );
                            if handled {
                                self.interaction.dragging_canvas =
                                    Some((target.id, name, rect, x, y));
                                return EventOutcome {
                                    action: None,
                                    needs_redraw: true,
                                    handled: true,
                                };
                            }
                        }
                    }
                }
                let prev_focus = self.hit_targets.focused_id();
                let action = self.pointer_click(x, y);
                // Capture a divider drag before any text-field selection drag.
                self.begin_split_drag(x, y);
                // Then a tab drag (a sub-threshold press still resolves the click action above).
                if self.interaction.dragging_split_id.is_none() {
                    self.begin_tab_drag(x, y);
                }
                if self.interaction.dragging_split_id.is_none()
                    && self.interaction.dragging_tab.is_none()
                {
                    if let Some(fid) = self.hit_targets.focused_id() {
                        self.begin_control_drag(fid, x, y);
                    }
                }
                self.interaction.dragging_text_id = if self.interaction.dragging_split_id.is_some()
                    || self.interaction.dragging_tab.is_some()
                    || self.interaction.dragging_control.is_some()
                {
                    None
                } else {
                    self.hit_targets
                        .focused_id()
                        .filter(|&id| self.is_text_field_node(id))
                };
                let focus_changed = self.hit_targets.focused_id() != prev_focus;
                let handled =
                    action.is_some() || focus_changed || self.interaction.has_active_drag();
                EventOutcome {
                    action,
                    needs_redraw: handled,
                    handled,
                }
            }
            UiEvent::PointerSecondary { x, y } => {
                // An open overlay (e.g. a context menu) closes on a click outside it first.
                if self.overlays.handle_outside_click(x, y) {
                    return EventOutcome {
                        action: None,
                        needs_redraw: true,
                        handled: true,
                    };
                }
                let action = self.pointer_right_click(x, y);
                EventOutcome {
                    action: action.clone(),
                    needs_redraw: action.is_some(),
                    handled: action.is_some(),
                }
            }
            UiEvent::PointerMultiClick { x, y, count } => {
                let action = self.pointer_click(x, y);
                self.interaction.dragging_text_id = None;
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
            UiEvent::PointerButtonDown {
                x,
                y,
                button,
                click_count,
            } => self.dispatch_pointer_button_down(x, y, button, click_count),
            UiEvent::PointerUp | UiEvent::PointerButtonUp { button: PointerButton::Primary } => {
                let was_canvas_drag = if let Some((_, name, rect, lx, ly)) =
                    self.interaction.dragging_canvas.take()
                {
                    crate::ui_widgets::canvas_paint::dispatch_canvas_pointer(
                        &name,
                        crate::ui_widgets::canvas_paint::CanvasPointerEvent::Up {
                            x: lx - rect.x,
                            y: ly - rect.y,
                            rect,
                        },
                    )
                } else {
                    false
                };
                let was_sb_drag = self.end_scrollbar_drag();
                let tab_action = self.commit_tab_drag();
                let was_tab_drag = tab_action.is_some();
                let was_text_drag = self.interaction.dragging_text_id.take().is_some();
                let was_split_drag = self.interaction.dragging_split_id.take().is_some();
                let was_ctrl_drag = self.end_control_drag();
                self.interaction.split_drag_origin = None;
                EventOutcome {
                    action: tab_action,
                    needs_redraw: was_canvas_drag || was_tab_drag || was_sb_drag || was_ctrl_drag,
                    handled: was_canvas_drag
                        || was_text_drag
                        || was_split_drag
                        || was_tab_drag
                        || was_sb_drag
                        || was_ctrl_drag,
                }
            }
            UiEvent::PointerButtonUp { .. } => EventOutcome::default(),
            UiEvent::Scroll {
                x,
                y,
                dx,
                dy,
                phase,
            } => {
                if let Some(target) = self.hit_targets.hit_test(x, y).cloned() {
                    if let Some(node) = self.nodes.get(&target.id) {
                        if node.typed_kind() == astra_widgets::WidgetKind::Canvas
                            && node.label.as_deref().is_some_and(
                                crate::ui_widgets::canvas_paint::has_canvas_pointer_handler,
                            )
                        {
                            let cname = node.label.as_deref().unwrap_or_default();
                            let handled = crate::ui_widgets::canvas_paint::dispatch_canvas_pointer(
                                cname,
                                crate::ui_widgets::canvas_paint::CanvasPointerEvent::Wheel {
                                    x: x - target.rect.x,
                                    y: y - target.rect.y,
                                    dx,
                                    dy,
                                    rect: target.rect,
                                },
                            );
                            if handled {
                                return EventOutcome {
                                    action: None,
                                    needs_redraw: true,
                                    handled: true,
                                };
                            }
                        }
                    }
                }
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
            UiEvent::TouchDown { id, x, y } => self.dispatch_touch_down(id, x, y),
            UiEvent::TouchMove { id, x, y } => self.dispatch_touch_move(id, x, y),
            UiEvent::TouchUp { id, x, y } => self.dispatch_touch_up(id, x, y),
            UiEvent::TouchCancel { id } => self.dispatch_touch_cancel(id),
            UiEvent::KeyDown { key, mods } => self.dispatch_key_down(&key, mods),
        }
    }

    fn dispatch_key_down(&mut self, key: &str, mods: KeyMods) -> EventOutcome {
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
        self.semantics.set_focused(next);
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

fn action_or_focus(app: &AstraApp) -> bool {
    app.hit_targets.focused_id().is_some()
}

use crate::text_keymap::map_key_to_text_event;
pub use crate::text_keymap::map_key_to_text_event_with_policy;
