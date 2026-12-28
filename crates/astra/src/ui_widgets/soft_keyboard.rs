//! Declarative on-screen keyboard (`soft_keyboard`) widget built on [`crate::ui_widgets::osk`].
//!
//! Every key sets `.preserve_focus(true)` so tapping a key keeps focus and caret position
//! inside the active `TextField`, and uses `on_click_id` tokens prefixed with `osk:` so hosts
//! can route both mouse clicks and multi-touch lift commits cleanly.

use super::osk::{KeyAction, KeyLayer, KeySpec, OskState};
use astra_widgets::{Button, HStack, VStack, View, ViewExt};

/// Encodes a [`KeyAction`] into a stable `on_click_id` string token.
#[must_use]
pub fn encode_key_action_id(action: &KeyAction) -> String {
    match action {
        KeyAction::Char(c) => format!("osk:char:{c}"),
        KeyAction::Text(s) => format!("osk:text:{s}"),
        KeyAction::Space => "osk:space".to_owned(),
        KeyAction::Backspace => "osk:backspace".to_owned(),
        KeyAction::Enter => "osk:enter".to_owned(),
        KeyAction::Tab => "osk:tab".to_owned(),
        KeyAction::Shift => "osk:shift".to_owned(),
        KeyAction::SwitchLayer(KeyLayer::Letters) => "osk:layer:letters".to_owned(),
        KeyAction::SwitchLayer(KeyLayer::Symbols) => "osk:layer:symbols".to_owned(),
        KeyAction::SwitchLayer(KeyLayer::Numbers) => "osk:layer:numbers".to_owned(),
        KeyAction::SwitchLayer(KeyLayer::Pin) => "osk:layer:pin".to_owned(),
        KeyAction::Dismiss => "osk:dismiss".to_owned(),
    }
}

/// Decodes an `on_click_id` string produced by [`encode_key_action_id`] back into a [`KeyAction`].
#[must_use]
pub fn decode_key_action_id(id: &str) -> Option<KeyAction> {
    if let Some(ch_str) = id.strip_prefix("osk:char:") {
        let mut chars = ch_str.chars();
        let ch = chars.next()?;
        if chars.next().is_some() {
            return None;
        }
        return Some(KeyAction::Char(ch));
    }
    if let Some(text) = id.strip_prefix("osk:text:") {
        return Some(KeyAction::Text(text.to_owned()));
    }
    match id {
        "osk:space" => Some(KeyAction::Space),
        "osk:backspace" => Some(KeyAction::Backspace),
        "osk:enter" => Some(KeyAction::Enter),
        "osk:tab" => Some(KeyAction::Tab),
        "osk:shift" => Some(KeyAction::Shift),
        "osk:layer:letters" => Some(KeyAction::SwitchLayer(KeyLayer::Letters)),
        "osk:layer:symbols" => Some(KeyAction::SwitchLayer(KeyLayer::Symbols)),
        "osk:layer:numbers" => Some(KeyAction::SwitchLayer(KeyLayer::Numbers)),
        "osk:layer:pin" => Some(KeyAction::SwitchLayer(KeyLayer::Pin)),
        "osk:dismiss" => Some(KeyAction::Dismiss),
        _ => None,
    }
}

/// Renders an interactive on-screen keyboard row from [`KeySpec`] definitions.
#[must_use]
pub fn keyboard_row(keys: &[KeySpec], key_height: f32) -> impl View {
    let mut row = HStack::new(6.0);
    for spec in keys {
        let id = encode_key_action_id(&spec.action);
        let key_view = Button::new(spec.label.clone())
            .on_click_id(id)
            .preserve_focus(true)
            .flex_grow(spec.weight)
            .size(0.0, key_height);
        row = row.push(key_view);
    }
    row
}

/// Renders a complete declarative on-screen keyboard for the given [`OskState`].
#[must_use]
pub fn soft_keyboard(state: &OskState) -> impl View {
    let key_height = match state.layer {
        KeyLayer::Pin | KeyLayer::Numbers => 48.0,
        KeyLayer::Letters | KeyLayer::Symbols => 42.0,
    };
    let mut stack = VStack::new(6.0);
    for row in state.rows() {
        stack = stack.push(keyboard_row(&row, key_height));
    }
    stack.padding(8.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_id_round_trips_all_variants() {
        let cases = vec![
            KeyAction::Char('a'),
            KeyAction::Char('é'),
            KeyAction::Text(".com".to_owned()),
            KeyAction::Space,
            KeyAction::Backspace,
            KeyAction::Enter,
            KeyAction::Tab,
            KeyAction::Shift,
            KeyAction::SwitchLayer(KeyLayer::Letters),
            KeyAction::SwitchLayer(KeyLayer::Symbols),
            KeyAction::SwitchLayer(KeyLayer::Numbers),
            KeyAction::SwitchLayer(KeyLayer::Pin),
            KeyAction::Dismiss,
        ];
        for action in cases {
            let encoded = encode_key_action_id(&action);
            assert_eq!(decode_key_action_id(&encoded), Some(action));
        }
        assert_eq!(decode_key_action_id("other:action"), None);
    }
}
