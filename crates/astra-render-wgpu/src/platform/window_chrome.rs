//! Platform window chrome and cursor helpers for `winit` windows.
//!
//! Provides macOS unified transparent titlebar configuration and a lightweight
//! cursor enum that maps onto [`winit::window::CursorIcon`] without coupling
//! directly to upstream `astra_render::CursorStyle` while submodules sync.

use winit::window::{CursorIcon, Window, WindowAttributes};

/// Basic cursor shapes supported by the window chrome helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChromeCursor {
    #[default]
    Default,
    Pointer,
    Text,
    Move,
    Grab,
    Grabbing,
    ResizeHorizontal,
    ResizeVertical,
    Crosshair,
    NotAllowed,
    Wait,
}

impl ChromeCursor {
    /// Converts this cursor kind into a [`winit::window::CursorIcon`].
    #[must_use]
    pub const fn to_cursor_icon(self) -> CursorIcon {
        match self {
            Self::Default => CursorIcon::Default,
            Self::Pointer => CursorIcon::Pointer,
            Self::Text => CursorIcon::Text,
            Self::Move => CursorIcon::Move,
            Self::Grab => CursorIcon::Grab,
            Self::Grabbing => CursorIcon::Grabbing,
            Self::ResizeHorizontal => CursorIcon::EwResize,
            Self::ResizeVertical => CursorIcon::NsResize,
            Self::Crosshair => CursorIcon::Crosshair,
            Self::NotAllowed => CursorIcon::NotAllowed,
            Self::Wait => CursorIcon::Wait,
        }
    }
}

impl From<ChromeCursor> for CursorIcon {
    fn from(cursor: ChromeCursor) -> Self {
        cursor.to_cursor_icon()
    }
}

/// Applies macOS unified titlebar styling (transparent titlebar, full-size content
/// view, hidden title text) to `attrs`. No-op on non-macOS targets.
#[must_use]
pub fn apply_unified_titlebar(attrs: WindowAttributes) -> WindowAttributes {
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::WindowAttributesExtMacOS;
        attrs
            .with_titlebar_transparent(true)
            .with_fullsize_content_view(true)
            .with_title_hidden(true)
    }
    #[cfg(not(target_os = "macos"))]
    {
        attrs
    }
}

/// Applies a cursor style to the given `winit` window.
pub fn apply_cursor_style(window: &Window, cursor: impl Into<CursorIcon>) {
    window.set_cursor(cursor.into());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_cursor_maps_to_winit_icons() {
        assert_eq!(CursorIcon::from(ChromeCursor::Default), CursorIcon::Default);
        assert_eq!(CursorIcon::from(ChromeCursor::Pointer), CursorIcon::Pointer);
        assert_eq!(CursorIcon::from(ChromeCursor::Text), CursorIcon::Text);
        assert_eq!(
            CursorIcon::from(ChromeCursor::ResizeHorizontal),
            CursorIcon::EwResize
        );
        assert_eq!(
            CursorIcon::from(ChromeCursor::ResizeVertical),
            CursorIcon::NsResize
        );
        assert_eq!(
            CursorIcon::from(ChromeCursor::NotAllowed),
            CursorIcon::NotAllowed
        );
    }
}
