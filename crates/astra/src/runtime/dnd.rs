//! In-app drag-and-drop controller with MIME negotiation, hover tracking, and cancel support.
//!
//! Inspired by Slint's `data_transfer.rs`, decoupled from OS drag APIs so both desktop
//! adapters and headless tests share identical hit-testing and acceptance rules.

use astra_platform::DragDropPayload;
use astra_render::Rect;

/// Registered drop target zone advertising accepted MIME types.
#[derive(Debug, Clone, PartialEq)]
pub struct DropTarget {
    pub id: u64,
    pub rect: Rect,
    pub accepted_mimes: Vec<String>,
}

impl DropTarget {
    /// Returns `true` if this target accepts the MIME type of `payload`.
    #[must_use]
    pub fn accepts(&self, payload: &DragDropPayload) -> bool {
        if self.accepted_mimes.is_empty() {
            return true;
        }
        let mime = payload_mime(payload);
        self.accepted_mimes
            .iter()
            .any(|m| m == "*/*" || m.eq_ignore_ascii_case(mime))
    }
}

fn payload_mime(payload: &DragDropPayload) -> &str {
    match payload {
        DragDropPayload::Text(_) => "text/plain",
        DragDropPayload::Files(_) | DragDropPayload::Uri(_) => "text/uri-list",
        DragDropPayload::Custom { mime_type, .. } => mime_type.as_str(),
    }
}

/// Active drag operation state.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveDrag {
    pub source_id: u64,
    pub payload: DragDropPayload,
    pub cursor: (f32, f32),
    pub hovered_target: Option<u64>,
}

/// Stateful controller coordinating drag sources, drop targets, hover state, and drops.
#[derive(Debug, Default)]
pub struct DragDropController {
    targets: Vec<DropTarget>,
    active: Option<ActiveDrag>,
}

impl DragDropController {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear_targets(&mut self) {
        self.targets.clear();
    }

    pub fn register_target(&mut self, target: DropTarget) {
        self.targets.push(target);
    }

    /// Starts dragging `payload` from `source_id`.
    pub fn begin_drag(&mut self, source_id: u64, payload: DragDropPayload, cursor: (f32, f32)) {
        self.active = Some(ActiveDrag {
            source_id,
            payload,
            cursor,
            hovered_target: None,
        });
        self.update_hover(cursor.0, cursor.1);
    }

    /// Updates cursor position and returns the topmost accepting drop target ID, if any.
    pub fn update_hover(&mut self, x: f32, y: f32) -> Option<u64> {
        let drag = self.active.as_mut()?;
        drag.cursor = (x, y);
        let hovered = self.targets.iter().rev().find_map(|t| {
            let inside = x >= t.rect.x
                && x <= t.rect.x + t.rect.width
                && y >= t.rect.y
                && y <= t.rect.y + t.rect.height;
            (inside && t.accepts(&drag.payload)).then_some(t.id)
        });
        drag.hovered_target = hovered;
        hovered
    }

    /// Completes the active drag at `(x, y)`, returning `(target_id, payload)` if accepted.
    pub fn finish_drop(&mut self, x: f32, y: f32) -> Option<(u64, DragDropPayload)> {
        let target_id = self.update_hover(x, y)?;
        let drag = self.active.take()?;
        Some((target_id, drag.payload))
    }

    /// Cancels any active drag (e.g. on `Escape` or window focus loss).
    pub fn cancel(&mut self) -> bool {
        self.active.take().is_some()
    }

    #[must_use]
    pub fn active_drag(&self) -> Option<&ActiveDrag> {
        self.active.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dnd_negotiates_mimes_tracks_hover_drops_and_cancels() {
        let mut dnd = DragDropController::new();
        dnd.register_target(DropTarget {
            id: 1,
            rect: Rect::new(0.0, 0.0, 100.0, 100.0),
            accepted_mimes: vec!["text/uri-list".into()],
        });
        dnd.register_target(DropTarget {
            id: 2,
            rect: Rect::new(120.0, 0.0, 100.0, 100.0),
            accepted_mimes: vec!["text/plain".into()],
        });

        dnd.begin_drag(99, DragDropPayload::Text("hello".into()), (50.0, 50.0));
        // Target 1 rejects text/plain.
        assert_eq!(dnd.active_drag().and_then(|d| d.hovered_target), None);
        assert_eq!(dnd.update_hover(150.0, 50.0), Some(2));
        let dropped = dnd.finish_drop(150.0, 50.0);
        assert_eq!(dropped, Some((2, DragDropPayload::Text("hello".into()))));
        assert!(dnd.active_drag().is_none());

        dnd.begin_drag(
            99,
            DragDropPayload::Files(vec!["a.png".into()]),
            (20.0, 20.0),
        );
        assert_eq!(dnd.active_drag().and_then(|d| d.hovered_target), Some(1));
        assert!(dnd.cancel());
        assert!(!dnd.cancel());
    }
}
