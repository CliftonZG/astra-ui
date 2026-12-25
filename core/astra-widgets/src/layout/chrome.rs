//! Declarative frameless window-chrome drag & edge-resize views inspired by Floem.

use crate::view::{View, ViewId, ViewModifier, ViewNode};
use serde::{Deserialize, Serialize};

/// Resize handle edge or corner for [`DragResizeWindowArea`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResizeEdge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl ResizeEdge {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
            Self::TopLeft => "top_left",
            Self::TopRight => "top_right",
            Self::BottomLeft => "bottom_left",
            Self::BottomRight => "bottom_right",
        }
    }
}

/// Declarative region allowing pointer drags to move a frameless native window.
pub struct DragWindowArea {
    pub modifiers: ViewModifier,
    child: Option<ViewNode>,
}

impl DragWindowArea {
    #[must_use]
    pub fn new(child: impl View) -> Self {
        let mut tmp = 1;
        Self {
            modifiers: ViewModifier::default(),
            child: Some(child.into_node(&mut tmp)),
        }
    }

    #[must_use]
    pub fn empty() -> Self {
        Self {
            modifiers: ViewModifier::default(),
            child: None,
        }
    }
}

impl View for DragWindowArea {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let children = self.child.into_iter().collect();
        ViewNode {
            id,
            kind: "DragWindowArea".into(),
            label: Some("drag".into()),
            spacing: 0.0,
            modifiers: self.modifiers,
            children,
        }
    }
}

/// Declarative edge/corner zone allowing pointer drags to resize a frameless native window.
pub struct DragResizeWindowArea {
    pub edge: ResizeEdge,
    pub modifiers: ViewModifier,
}

impl DragResizeWindowArea {
    #[must_use]
    pub fn new(edge: ResizeEdge) -> Self {
        Self {
            edge,
            modifiers: ViewModifier::default(),
        }
    }
}

impl View for DragResizeWindowArea {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        ViewNode {
            id,
            kind: "DragResizeWindowArea".into(),
            label: Some(self.edge.as_str().into()),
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
    fn chrome_views_emit_expected_kinds_and_edge_labels() {
        let mut id = 1;
        let drag = DragWindowArea::empty().into_node(&mut id);
        assert_eq!(drag.kind, "DragWindowArea");
        let resize = DragResizeWindowArea::new(ResizeEdge::BottomRight).into_node(&mut id);
        assert_eq!(resize.kind, "DragResizeWindowArea");
        assert_eq!(resize.label.as_deref(), Some("bottom_right"));
    }
}
