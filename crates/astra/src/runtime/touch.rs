//! Multi-touch contact dispatch helpers for [`AstraApp`].
//!
//! Each active contact is tracked independently by `pointer_id` inside
//! `InteractionState::active_touches`, enabling two-thumb typing, Shift+key chording,
//! slide-off cancellation, and OS `TouchCancel` handling without clobbering other
//! contacts or stealing focus from an active `TextField`.

use super::events::EventOutcome;
use super::interaction::ActiveTouch;
use crate::AstraApp;

impl AstraApp {
    /// Returns the number of currently active multi-touch contacts.
    #[must_use]
    pub fn active_touch_count(&self) -> usize {
        self.interaction.active_touches.len()
    }

    /// Returns the currently active contact for `id`, if any.
    #[must_use]
    pub fn active_touch(&self, id: u64) -> Option<&ActiveTouch> {
        self.interaction.active_touches.get(&id)
    }

    pub(crate) fn dispatch_touch_down(&mut self, id: u64, x: f32, y: f32) -> EventOutcome {
        let hit = self.hit_targets.hit_test(x, y).cloned();
        let enabled_hit = hit.filter(|t| t.enabled);
        let preserve_focus = enabled_hit.as_ref().is_some_and(|t| t.preserve_focus);
        let action = enabled_hit.as_ref().and_then(|t| t.action.clone());
        let target_id = enabled_hit.as_ref().map(|t| t.id);

        let mut focus_changed = false;
        if let Some(target) = enabled_hit.as_ref() {
            if !preserve_focus && target.focusable {
                let outcome = self.hit_targets.dispatch_click(x, y);
                focus_changed = outcome.focus_change.is_some();
                if let Some((prev, next)) = outcome.focus_change {
                    if let Some(prev_id) = prev {
                        self.render.mark_paint_dirty(prev_id);
                    }
                    if let Some(next_id) = next {
                        self.render.mark_paint_dirty(next_id);
                    }
                }
            }
        }

        self.interaction.active_touches.insert(
            id,
            ActiveTouch {
                id,
                target_id,
                action,
                preserve_focus,
                start_x: x,
                start_y: y,
                last_x: x,
                last_y: y,
            },
        );

        if let Some(out) = target_id.and_then(|id| self.slider_at(id, x)) {
            return out;
        }

        EventOutcome {
            action: None,
            needs_redraw: target_id.is_some() || focus_changed,
            handled: target_id.is_some() || focus_changed,
        }
    }

    pub(crate) fn dispatch_touch_move(&mut self, id: u64, x: f32, y: f32) -> EventOutcome {
        let Some(touch) = self.interaction.active_touches.get_mut(&id) else {
            return EventOutcome::default();
        };
        let moved = (touch.last_x - x).abs() > f32::EPSILON || (touch.last_y - y).abs() > f32::EPSILON;
        touch.last_x = x;
        touch.last_y = y;
        let target_id = touch.target_id;
        if let Some(out) = target_id.and_then(|id| self.slider_at(id, x)) {
            return out;
        }
        EventOutcome {
            action: None,
            needs_redraw: moved && target_id.is_some(),
            handled: target_id.is_some(),
        }
    }

    pub(crate) fn dispatch_touch_up(&mut self, id: u64, x: f32, y: f32) -> EventOutcome {
        let Some(touch) = self.interaction.active_touches.remove(&id) else {
            return EventOutcome::default();
        };
        let current_hit = self
            .hit_targets
            .hit_test(x, y)
            .filter(|t| t.enabled)
            .map(|t| t.id);

        // Commit the press action only when the finger lifts inside the same target
        // (slide-off cancellation mirrors mobile OSK ergonomics).
        let action = if touch.target_id.is_some() && current_hit == touch.target_id {
            touch.action
        } else {
            None
        };
        if let Some(ref act) = action {
            self.callbacks.invoke_click(act);
        }
        EventOutcome {
            needs_redraw: touch.target_id.is_some() || action.is_some(),
            handled: touch.target_id.is_some() || action.is_some(),
            action,
        }
    }

    pub(crate) fn dispatch_touch_cancel(&mut self, id: u64) -> EventOutcome {
        let removed = self.interaction.active_touches.remove(&id);
        EventOutcome {
            action: None,
            needs_redraw: removed.is_some(),
            handled: removed.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::events::UiEvent;
    use crate::text::text_input::TextInputEvent;
    use crate::{AstraApp, Constraints, StyleSheet, ThemeTokens};
    use astra_widgets::{Button, HStack, VStack, View, ViewExt, WidgetKind};
    use crate::ui_widgets::ui::text_field;

    fn mount(view: impl View) -> AstraApp {
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let mut next_id = 1;
        app.mount_view_node(
            view.into_node(&mut next_id),
            Constraints {
                max_width: 400.0,
                max_height: 400.0,
            },
        );
        app
    }

    fn rect_center(app: &AstraApp, action: &str) -> (f32, f32) {
        let target = app
            .hit_targets
            .targets()
            .iter()
            .find(|t| t.action.as_deref() == Some(action))
            .expect("target action must exist");
        (
            target.rect.x + target.rect.width * 0.5,
            target.rect.y + target.rect.height * 0.5,
        )
    }

    #[test]
    fn concurrent_touches_commit_independently_and_slide_off_cancels() {
        let mut app = mount(
            HStack::new(8.0)
                .push(Button::new("A").on_click_id("key_a").preserve_focus(true))
                .push(Button::new("B").on_click_id("key_b").preserve_focus(true)),
        );
        let (ax, ay) = rect_center(&app, "key_a");
        let (bx, by) = rect_center(&app, "key_b");

        app.dispatch_event(UiEvent::TouchDown { id: 1, x: ax, y: ay });
        app.dispatch_event(UiEvent::TouchDown { id: 2, x: bx, y: by });
        assert_eq!(app.active_touch_count(), 2);

        // Slide finger 1 far away and lift -> cancelled, finger 2 still active.
        let out_a = app.dispatch_event(UiEvent::TouchUp {
            id: 1,
            x: ax + 500.0,
            y: ay + 500.0,
        });
        assert_eq!(out_a.action, None);
        assert_eq!(app.active_touch_count(), 1);

        // Lift finger 2 on its own key -> commits "key_b".
        let out_b = app.dispatch_event(UiEvent::TouchUp { id: 2, x: bx, y: by });
        assert_eq!(out_b.action.as_deref(), Some("key_b"));
        assert_eq!(app.active_touch_count(), 0);
    }

    #[test]
    fn touch_cancel_drops_only_target_contact() {
        let mut app = mount(
            HStack::new(8.0)
                .push(Button::new("A").on_click_id("key_a").preserve_focus(true))
                .push(Button::new("B").on_click_id("key_b").preserve_focus(true)),
        );
        let (ax, ay) = rect_center(&app, "key_a");
        let (bx, by) = rect_center(&app, "key_b");

        app.dispatch_event(UiEvent::TouchDown { id: 10, x: ax, y: ay });
        app.dispatch_event(UiEvent::TouchDown { id: 20, x: bx, y: by });

        let cancelled = app.dispatch_event(UiEvent::TouchCancel { id: 10 });
        assert!(cancelled.handled);
        assert_eq!(cancelled.action, None);
        assert_eq!(app.active_touch_count(), 1);
        assert!(app.active_touch(20).is_some());
    }

    #[test]
    fn preserve_focus_keeps_text_field_focused_and_cursor_intact() {
        let mut app = mount(
            VStack::new(8.0)
                .push(text_field("Type here").size(240.0, 36.0))
                .push(
                    Button::new("Key A")
                        .on_click_id("osk_a")
                        .preserve_focus(true),
                ),
        );

        let tf_id = app
            .hit_targets
            .targets()
            .iter()
            .find(|t| app.nodes.get(&t.id).is_some_and(|n| n.typed_kind() == WidgetKind::TextField))
            .expect("text field target")
            .id;
        let tf_rect = app.layout.rect(tf_id).expect("text field rect");

        // Focus text field and type "hello" so cursor sits at 5.
        app.dispatch_event(UiEvent::PointerDown {
            x: tf_rect.x + 12.0,
            y: tf_rect.y + 12.0,
        });
        app.dispatch_event(UiEvent::Text(TextInputEvent::Insert("hello".into())));
        assert_eq!(app.hit_targets.focused_id(), Some(tf_id));
        assert_eq!(app.text_states.get(&tf_id).map(|s| s.cursor), Some(5));

        // Click preserve_focus key via mouse -> fires action, keeps focus & cursor.
        let (kx, ky) = rect_center(&app, "osk_a");
        let click_out = app.dispatch_event(UiEvent::PointerDown { x: kx, y: ky });
        assert_eq!(click_out.action.as_deref(), Some("osk_a"));
        assert_eq!(app.hit_targets.focused_id(), Some(tf_id));
        assert_eq!(app.text_states.get(&tf_id).map(|s| s.cursor), Some(5));

        // Tap preserve_focus key via multi-touch -> fires action on lift, keeps focus & cursor.
        app.dispatch_event(UiEvent::TouchDown { id: 1, x: kx, y: ky });
        let touch_out = app.dispatch_event(UiEvent::TouchUp { id: 1, x: kx, y: ky });
        assert_eq!(touch_out.action.as_deref(), Some("osk_a"));
        assert_eq!(app.hit_targets.focused_id(), Some(tf_id));
        assert_eq!(app.text_states.get(&tf_id).map(|s| s.cursor), Some(5));
    }
}
