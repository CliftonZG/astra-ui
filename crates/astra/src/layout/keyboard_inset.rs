//! Keyboard-avoiding viewport inset calculator for soft/on-screen keyboards.
//!
//! Computes the exact vertical scroll offset needed to keep a focused input field visible
//! above an active soft keyboard with comfortable breathing room.

/// Computes the vertical inset and suggested scroll delta to keep a focused rect visible.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyboardAvoidance {
    /// Bottom viewport height occluded by the soft keyboard (logical px).
    pub occluded_height: f32,
    /// Minimum scroll-down delta required to bring the focused rect above the keyboard.
    pub scroll_delta_y: f32,
    /// Remaining unobstructed viewport height above the keyboard.
    pub visible_height: f32,
}

/// Calculates keyboard avoidance metrics given viewport height, keyboard height, focused rect,
/// and extra bottom clearance padding.
#[must_use]
pub fn compute_keyboard_avoidance(
    viewport_height: f32,
    keyboard_height: f32,
    focused_top: f32,
    focused_height: f32,
    clearance: f32,
) -> KeyboardAvoidance {
    let occluded = keyboard_height.max(0.0).min(viewport_height.max(0.0));
    let visible = (viewport_height - occluded).max(0.0);
    let focused_bottom = focused_top + focused_height.max(0.0) + clearance.max(0.0);
    let scroll_delta_y = (focused_bottom - visible).max(0.0);
    KeyboardAvoidance {
        occluded_height: occluded,
        scroll_delta_y,
        visible_height: visible,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolls_only_when_focused_field_is_occluded() {
        let safe = compute_keyboard_avoidance(800.0, 300.0, 120.0, 40.0, 16.0);
        assert_eq!(safe.visible_height, 500.0);
        assert_eq!(safe.scroll_delta_y, 0.0);

        let covered = compute_keyboard_avoidance(800.0, 300.0, 520.0, 40.0, 16.0);
        assert_eq!(covered.scroll_delta_y, 76.0);
    }
}
