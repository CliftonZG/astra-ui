//! Declarative immediate-mode 2D [`Canvas`] view inspired by Floem's `views/canvas.rs`.

use crate::view::{View, ViewId, ViewModifier, ViewNode};

/// Explicit-size custom drawing surface embedded inside a retained Astra layout tree.
pub struct Canvas {
    pub name: String,
    pub width: f32,
    pub height: f32,
    pub modifiers: ViewModifier,
}

impl Canvas {
    #[must_use]
    pub fn new(name: impl Into<String>, width: f32, height: f32) -> Self {
        Self {
            name: name.into(),
            width: width.max(1.0),
            height: height.max(1.0),
            modifiers: ViewModifier {
                width: Some(width.max(1.0)),
                height: Some(height.max(1.0)),
                ..ViewModifier::default()
            },
        }
    }
}

impl View for Canvas {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        ViewNode {
            id,
            kind: "Canvas".into(),
            label: Some(self.name.into()),
            spacing: 0.0,
            modifiers: self.modifiers,
            children: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_preserves_dimensions_and_name() {
        let mut id = 1;
        let node = Canvas::new("waveform", 320.0, 120.0).into_node(&mut id);
        assert_eq!(node.kind, "Canvas");
        assert_eq!(node.label.as_deref(), Some("waveform"));
        assert_eq!(node.modifiers.width, Some(320.0));
        assert_eq!(node.modifiers.height, Some(120.0));
    }
}
