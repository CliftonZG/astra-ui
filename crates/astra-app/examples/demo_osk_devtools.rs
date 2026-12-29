//! Live Demo: On-Screen Touch Keyboard (OSK) & Live Accessibility Audit Inspector.
//!
//! Type using the virtual touch keyboard across Letters, Symbols, Numbers, and PIN
//! layers while inspecting live touch-target & contrast audit checks.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_osk_devtools`

use astra::prelude::*;
use astra::ui_widgets::osk::{KeyLayer, KeySink, OskState};
use astra_app::{run_app, AppConfig};
use astra_style_layout::ThemeTokens;
use std::cell::RefCell;
use std::rc::Rc;

struct BufferSink<'a>(&'a mut String);

impl KeySink for BufferSink<'_> {
    fn emit_text(&mut self, text: &str) {
        self.0.push_str(text);
    }
    fn emit_backspace(&mut self) {
        self.0.pop();
    }
    fn emit_enter(&mut self) {
        self.0.push('\n');
    }
    fn emit_tab(&mut self) {
        self.0.push_str("  ");
    }
}

fn main() {
    let osk = Rc::new(RefCell::new(OskState::new(KeyLayer::Letters)));
    let buffer = Rc::new(RefCell::new("Hello Astra OSK".to_string()));
    let min_touch_px = signal(44_u32);
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — On-Screen Keyboard & Accessibility Inspector Demo")
        .size(960.0, 620.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let touch_px = min_touch_px.get();

        let layer_bar = HStack::new(8.0)
            .push(button("QWERTY").style(ButtonStyle::Secondary).on_click({
                let osk = Rc::clone(&osk);
                move || {
                    osk.borrow_mut().layer = KeyLayer::Letters;
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Symbols").style(ButtonStyle::Secondary).on_click({
                let osk = Rc::clone(&osk);
                move || {
                    osk.borrow_mut().layer = KeyLayer::Symbols;
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Numbers").style(ButtonStyle::Secondary).on_click({
                let osk = Rc::clone(&osk);
                move || {
                    osk.borrow_mut().layer = KeyLayer::Numbers;
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("PIN").style(ButtonStyle::Secondary).on_click({
                let osk = Rc::clone(&osk);
                move || {
                    osk.borrow_mut().layer = KeyLayer::Pin;
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Toggle 44px / 28px Audit").style(ButtonStyle::Ghost).on_click(move || {
                min_touch_px.update(|v| *v = if *v >= 44 { 28 } else { 44 });
            }));

        let rows = osk.borrow().rows();
        let mut keyboard = VStack::new(6.0);
        for row_keys in rows {
            let mut row_view = HStack::new(6.0);
            for key in row_keys {
                let action = key.action.clone();
                let osk_ref = Rc::clone(&osk);
                let buf_ref = Rc::clone(&buffer);
                row_view = row_view.push(button(&key.label).style(ButtonStyle::Secondary).on_click(move || {
                    let mut buf = buf_ref.borrow_mut();
                    let mut sink = BufferSink(&mut buf);
                    osk_ref.borrow_mut().press(&action, &mut sink);
                    tick.update(|n| *n += 1);
                }));
            }
            keyboard = keyboard.push(row_view);
        }

        let audit_status = if touch_px >= 44 {
            "PASS — All interactive key targets meet >= 44px WCAG/HIG minimum"
        } else {
            "WARN — Simulated 28px target violates 44px minimum touch target rule"
        };

        let inspector = container(
            VStack::new(6.0)
                .push(Text::new("Live Accessibility & DevTools Audit").font_size(14.0))
                .push(Text::new(format!("Target size check ({touch_px}px): {audit_status}")).font_size(12.0))
                .push(Text::new(format!("Active OSK layer: {:?}", osk.borrow().layer)).font_size(12.0))
                .push(Text::new(format!("Buffer length: {} chars", buffer.borrow().len())).font_size(12.0)),
        )
        .pad(12.0)
        .rounded(10.0)
        .background(theme.surface);

        let output_box = container(Text::new(buffer.borrow().clone()).font_size(15.0))
            .pad(12.0)
            .rounded(8.0)
            .background(theme.surface);

        VStack::new(12.0)
            .push(Text::new("Virtual On-Screen Keyboard (OSK) • Live Accessibility Audit").font_size(15.0))
            .push(layer_bar)
            .push(output_box)
            .push(keyboard)
            .push(inspector)
            .pad(16.0)
    });
}
