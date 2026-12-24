//! Pointer cursor and per-node interaction state primitives.

use serde::{Deserialize, Serialize};

/// Logical cursor shape requested by an interactive surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CursorStyle {
    #[default]
    Default,
    Pointer,
    Text,
    ColResize,
    RowResize,
    Grab,
    Grabbing,
}

/// Per-node interactive state flags and preferred cursor shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct InteractionState {
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
    pub cursor: CursorStyle,
}

impl InteractionState {
    /// Creates a new idle interaction state with [`CursorStyle::Default`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            hovered: false,
            pressed: false,
            focused: false,
            cursor: CursorStyle::Default,
        }
    }

    /// Returns `true` if any interaction flag (`hovered`, `pressed`, or `focused`) is set.
    #[must_use]
    pub const fn is_active(self) -> bool {
        self.hovered || self.pressed || self.focused
    }
}
