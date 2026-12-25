//! Named editing state survives changes to the order of sibling views.

use crate::AstraApp;
use astra_widgets::EditableTextState;
use std::collections::BTreeMap;

pub(crate) struct SavedFields {
    buffers: BTreeMap<String, (String, EditableTextState)>,
    focused: Option<String>,
}

impl AstraApp {
    /// Read a mounted text field or editor by its `field_id`.
    pub fn field_value(&self, name: &str) -> Option<&str> {
        let id = self.named_fields.get(name)?;
        self.text_field_value(*id)
    }

    /// Replace the text and reset selection and undo history. Returns false for an unknown name.
    pub fn set_field_value(&mut self, name: &str, value: impl Into<String>) -> bool {
        let Some(&id) = self.named_fields.get(name) else {
            return false;
        };
        self.text_states.insert(id, EditableTextState::new(value));
        self.render.mark_paint_dirty(id);
        true
    }

    /// Focus a mounted field. An unknown name leaves focus unchanged and returns false.
    pub fn focus_field(&mut self, name: &str) -> bool {
        let Some(&id) = self.named_fields.get(name) else {
            return false;
        };
        self.change_focus(Some(id));
        true
    }

    /// Apply field writes a handler queued via `astra_widgets::request_set_field_value` (e.g.
    /// clearing the composer after Send). Called by the host at the start of each frame. Unknown
    /// field ids are ignored.
    pub(crate) fn apply_pending_field_writes(&mut self) {
        for (name, value) in astra_widgets::take_pending_field_writes() {
            self.set_field_value(&name, value);
        }
    }

    /// Publish every named field's current value to the callback bus, so a click (or any) handler
    /// can read live input text it does not own (e.g. a Send button reading the composer). The
    /// host calls this after each frame; app code reads via `astra_widgets::current_field_value`.
    pub(crate) fn publish_field_snapshot(&self) {
        let snapshot = self
            .named_fields
            .iter()
            .filter_map(|(name, &id)| {
                self.text_field_value(id)
                    .map(|v| (name.clone(), v.to_owned()))
            })
            .collect();
        astra_widgets::publish_field_values(snapshot);
    }

    /// Release keyboard focus without changing the current selection.
    pub fn clear_focus(&mut self) {
        self.change_focus(None);
    }

    fn change_focus(&mut self, target: Option<u64>) {
        if let Some((previous, next)) = self.hit_targets.set_focus(target) {
            self.semantics.set_focused(next);
            self.mark_focus_change_dirty(previous, next);
        }
    }

    pub(crate) fn take_named_fields(&mut self) -> SavedFields {
        let mut saved = SavedFields {
            buffers: BTreeMap::new(),
            focused: None,
        };
        for (name, id) in std::mem::take(&mut self.named_fields) {
            if self.hit_targets.focused_id() == Some(id) {
                saved.focused = Some(name.clone());
            }
            if let Some(buffer) = self.text_states.remove(&id) {
                let kind = self
                    .nodes
                    .get(&id)
                    .map(|node| node.kind.clone())
                    .unwrap_or_default();
                saved.buffers.insert(name, (kind, buffer));
            }
        }
        saved
    }

    pub(crate) fn restore_named_fields(&mut self, mut saved: SavedFields) {
        // A remount can reuse the old ID of an unrelated, unnamed field.
        let mut focus = None;
        for (name, &id) in &self.named_fields {
            let previous = saved
                .buffers
                .remove(name)
                .filter(|(kind, _)| self.nodes.get(&id).is_some_and(|node| &node.kind == kind));
            if previous.is_some() && saved.focused.as_ref() == Some(name) {
                focus = Some(name.clone());
            }
            let buffer = previous.map(|(_, buffer)| buffer).unwrap_or_default();
            self.text_states.insert(id, buffer);
        }
        if let Some(name) = focus {
            self.focus_field(&name);
        }
    }
}
