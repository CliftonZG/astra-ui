//! Translate winit input into Astra's platform-independent events.

use astra::events::KeyMods;
use astra_widgets::ScrollPhase;
use winit::event::{MouseScrollDelta, TouchPhase};
use winit::keyboard::{Key, NamedKey};
use winit::window::CursorIcon;

const LINE_HEIGHT: f32 = 40.0;

/// The key name `UiEvent::KeyDown` expects, or `None` for keys Astra does not use. Printable keys
/// use the produced `text` (which honors Shift and the keyboard layout); shortcuts use the key.
pub fn key_name(key: &Key, text: Option<&str>, mods: KeyMods) -> Option<String> {
    let named = match key {
        Key::Named(named) => named,
        Key::Character(c) if mods.primary => return Some(c.to_string()),
        _ => {
            let text = text?;
            return (!text.chars().any(char::is_control)).then(|| text.to_string());
        }
    };
    let name = match named {
        NamedKey::Enter => "Enter",
        NamedKey::Tab => "Tab",
        NamedKey::Space => "Space",
        NamedKey::Backspace => "Backspace",
        NamedKey::Delete => "Delete",
        NamedKey::Escape => "Escape",
        NamedKey::ArrowLeft => "ArrowLeft",
        NamedKey::ArrowRight => "ArrowRight",
        NamedKey::ArrowUp => "ArrowUp",
        NamedKey::ArrowDown => "ArrowDown",
        NamedKey::Home => "Home",
        NamedKey::End => "End",
        NamedKey::PageUp => "PageUp",
        NamedKey::PageDown => "PageDown",
        _ => return None,
    };
    Some(name.to_string())
}

/// Wheel movement in logical pixels, positive meaning "scroll toward later content".
pub fn scroll_delta(delta: MouseScrollDelta, scale: f64) -> (f32, f32) {
    match delta {
        MouseScrollDelta::LineDelta(x, y) => (-x * LINE_HEIGHT, -y * LINE_HEIGHT),
        MouseScrollDelta::PixelDelta(p) => (-(p.x / scale) as f32, -(p.y / scale) as f32),
    }
}

/// A plain mouse wheel only reports `Moved`, which Astra treats as a one-shot gesture.
pub fn scroll_phase(phase: TouchPhase) -> ScrollPhase {
    match phase {
        TouchPhase::Started => ScrollPhase::Started,
        TouchPhase::Moved => ScrollPhase::Moved,
        TouchPhase::Ended => ScrollPhase::Ended,
        TouchPhase::Cancelled => ScrollPhase::Cancelled,
    }
}

/// Maps an Astra cursor token (`"pointer"`, `"text"`, `"col-resize"`, …) to a native `CursorIcon`.
pub fn cursor_icon(token: Option<&str>) -> CursorIcon {
    match token {
        Some("pointer") => CursorIcon::Pointer,
        Some("text") => CursorIcon::Text,
        Some("col-resize") => CursorIcon::ColResize,
        Some("row-resize") => CursorIcon::RowResize,
        Some("grab") => CursorIcon::Grab,
        Some("grabbing") => CursorIcon::Grabbing,
        Some("move") => CursorIcon::Move,
        Some("crosshair") => CursorIcon::Crosshair,
        Some("not-allowed") => CursorIcon::NotAllowed,
        _ => CursorIcon::Default,
    }
}

/// Returns `true` when the current OS scroll event is post-release inertia/momentum.
///
/// Uses AppKit's `NSEvent.momentumPhase` on macOS and returns `false` elsewhere.
#[must_use]
pub fn is_scroll_momentum_event() -> bool {
    astra_render_wgpu::platform::window_chrome::macos_current_event_is_momentum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printable_keys_use_the_typed_text_and_shortcuts_use_the_key() {
        let plain = KeyMods::default();
        let cmd = KeyMods {
            primary: true,
            ..plain
        };
        let a = Key::Character("a".into());
        assert_eq!(key_name(&a, Some("A"), plain).as_deref(), Some("A"));
        assert_eq!(key_name(&a, None, cmd).as_deref(), Some("a"));
        assert_eq!(
            key_name(&Key::Named(NamedKey::Enter), Some("\r"), plain).as_deref(),
            Some("Enter")
        );
        assert_eq!(key_name(&Key::Named(NamedKey::Shift), None, plain), None);
    }
}
