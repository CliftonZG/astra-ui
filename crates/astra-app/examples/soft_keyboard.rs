//! Minimal showcase wiring `OskState`, `soft_keyboard`, and a `TextField` that keeps focus
//! while tapping on-screen keys via `.preserve_focus(true)`.

use astra::ui_widgets::osk::{KeyLayer, OskState};
use astra::ui_widgets::soft_keyboard::soft_keyboard;
use astra::ui_widgets::ui::{text, text_field, vstack};
use astra_widgets::{View, ViewExt};

fn build_demo(osk: &OskState) -> impl View {
    vstack(12.0)
        .push(text("Astra On-Screen Keyboard").text_size(20.0))
        .push(text_field("Tap keys below without losing focus").size(360.0, 38.0))
        .push(soft_keyboard(osk))
        .padding(16.0)
}

fn main() {
    let letters = OskState::new(KeyLayer::Letters);
    let _letters_view = build_demo(&letters);
    let pin = OskState::new(KeyLayer::Pin);
    let _pin_view = build_demo(&pin);
    println!("Built soft_keyboard showcase views for Letters and Pin layers.");
}
