//! Live Demo: Commerce, Cards & Interactive Chance Metaphors
//! (Physical Payment Card Preview with Flip-to-CVV, Scratch-Off Metallic Foil Card,
//! Mechanical Rolling Odometer, and Prize / Decision Wheel Spinner).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_commerce_chance`

use astra::prelude::*;
use astra::ui_widgets::commerce_chance::{
    odometer_view, payment_card_view, prize_wheel_view, scratch_card_view, OdometerSpec,
    PaymentCardSpec, PrizeWheelSpec, ScratchCardSpec,
};
use astra_app::{run_app, AppConfig};
use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let show_back = signal(false);
    let scratched = Rc::new(RefCell::new(ScratchCardSpec::default().scratched));
    let odometer_km = signal(42819.6_f32);
    let wheel_deg = signal(22.0_f32);
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Commerce, Cards & Interactive Chance")
        .size(960.0, 520.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();

        let card = payment_card_view(
            "payment_card",
            (310.0, 186.0),
            PaymentCardSpec {
                show_back: show_back.get(),
                ..PaymentCardSpec::default()
            },
            move || show_back.set(!show_back.get()),
        );

        let scratch_cb = scratched.clone();
        let scratch = scratch_card_view(
            "scratch_foil_card",
            (310.0, 140.0),
            ScratchCardSpec {
                scratched: scratched.borrow().clone(),
                ..ScratchCardSpec::default()
            },
            move |idx| {
                let mut s = scratch_cb.borrow_mut();
                if let Some(cell) = s.get_mut(idx) {
                    *cell = true;
                }
                tick.set(tick.get() + 1);
            },
        );

        let odo = odometer_view(
            "mech_odometer",
            (310.0, 68.0),
            OdometerSpec {
                value: odometer_km.get(),
                ..OdometerSpec::default()
            },
            move |v| odometer_km.set(v),
        );

        let wheel = prize_wheel_view(
            "prize_wheel",
            (250.0, 250.0),
            PrizeWheelSpec {
                angle_deg: wheel_deg.get(),
                ..PrizeWheelSpec::default()
            },
            move |deg| wheel_deg.set(deg),
        );

        let scratch_reset_ref = scratched.clone();
        let reset_foil_btn = button("Reset Foil")
            .on_click(move || {
                for cell in scratch_reset_ref.borrow_mut().iter_mut() {
                    *cell = false;
                }
                tick.set(tick.get() + 1);
            })
            .background(Color::rgba(0.18, 0.22, 0.28, 1.0))
            .foreground(Color::rgba(0.95, 0.97, 1.0, 1.0));

        let status = format!(
            "Card: {}  |  Odometer: {:.1} km  |  Wheel: {:.0}°",
            if show_back.get() { "CVV BACK" } else { "EMV FRONT" },
            odometer_km.get(),
            wheel_deg.get()
        );

        VStack::new(16.0)
            .push(
                HStack::new(12.0)
                    .push(txt!("Commerce, Cards & Interactive Chance").font_size(19.0).bold())
                    .push(spacer())
                    .push(txt!("{}", status).font_size(11.5).foreground(theme.accent)),
            )
            .push(
                HStack::new(18.0)
                    .push(
                        VStack::new(14.0)
                            .push(card)
                            .push(odo),
                    )
                    .push(
                        VStack::new(14.0)
                            .push(scratch)
                            .push(reset_foil_btn),
                    )
                    .push(wheel),
            )
            .push(
                txt!("Click the card to flip EMV/CVV, drag over the silver foil to scratch, roll the odometer, or spin the prize wheel.")
                    .font_size(11.5)
                    .foreground(Color::rgba(0.76, 0.80, 0.86, 1.0)),
            )
            .padding(20.0)
            .background(Color::rgba(0.04, 0.05, 0.07, 1.0))
            .fill_max_size()
    })
}
