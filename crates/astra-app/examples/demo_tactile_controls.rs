//! Live Demo: Mechanical & Tactile Interaction Metaphors
//! (Knurled Jog Wheel, Notched Rotary Selector, Combination Tumbler Drum,
//! Slide-to-Confirm Safety Rail, Hold-to-Confirm Radial Charge Ring,
//! and Aviation Guarded Flip-Cover Switch).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_tactile_controls`

use astra::prelude::*;
use astra::ui_widgets::tactile_controls::{
    guarded_switch_view, hold_to_confirm_view, jog_wheel_view, rotary_selector_view,
    slide_to_confirm_view, tumbler_lock_view, GuardedSwitchSpec, HoldConfirmSpec, JogWheelSpec,
    RotarySelectorSpec, SlideConfirmSpec, TumblerLockSpec,
};
use astra_app::{run_app, AppConfig};
use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let jog_val = signal(0.0_f32);
    let selector_idx = signal(2_usize);
    let digits = Rc::new(RefCell::new(vec![4_u8, 2, 0, 7]));
    let slide_prog = signal(0.0_f32);
    let slide_confirmed = signal(false);
    let hold_charge = signal(0.35_f32);
    let guard_open = signal(false);
    let guard_engaged = signal(false);
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Mechanical & Tactile Interaction Metaphors")
        .size(980.0, 560.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let positions = vec![
            "OFF".to_string(),
            "AUX".to_string(),
            "PHONO".to_string(),
            "TAPE".to_string(),
            "LINE".to_string(),
        ];
        let active_src = positions
            .get(selector_idx.get())
            .cloned()
            .unwrap_or_default();

        let digits_now = digits.borrow().clone();
        let code_str: String = digits_now.iter().map(|d| d.to_string()).collect();

        let digits_for_cb = digits.clone();
        let tumbler = tumbler_lock_view(
            "tumbler_vault",
            (250.0, 148.0),
            TumblerLockSpec {
                label: "VAULT CODE".into(),
                digits: digits_now,
                ..TumblerLockSpec::default()
            },
            move |idx, delta| {
                let mut d = digits_for_cb.borrow_mut();
                if let Some(slot) = d.get_mut(idx) {
                    *slot = ((*slot as i16 + delta as i16).rem_euclid(10)) as u8;
                }
                tick.set(tick.get() + 1);
            },
        );

        let jog = jog_wheel_view(
            "jog_scrub",
            (260.0, 96.0),
            JogWheelSpec {
                label: "TIMELINE JOG".into(),
                value: jog_val.get(),
                ..JogWheelSpec::default()
            },
            move |v| jog_val.set(v),
        );

        let selector = rotary_selector_view(
            "rotary_input",
            (156.0, 148.0),
            RotarySelectorSpec {
                label: "SOURCE".into(),
                positions,
                selected: selector_idx.get(),
                ..RotarySelectorSpec::default()
            },
            move |idx| selector_idx.set(idx),
        );

        let slide = slide_to_confirm_view(
            "slide_deploy",
            (310.0, 48.0),
            SlideConfirmSpec {
                prompt: "SLIDE TO RELEASE LOCK".into(),
                confirmed_label: "LOCK RELEASED".into(),
                progress: slide_prog.get(),
                confirmed: slide_confirmed.get(),
                ..SlideConfirmSpec::default()
            },
            move |p, done| {
                slide_prog.set(p);
                if done {
                    slide_confirmed.set(true);
                }
            },
        );

        let hold = hold_to_confirm_view(
            "hold_purge",
            (148.0, 148.0),
            HoldConfirmSpec {
                label: "PURGE".into(),
                charge: hold_charge.get(),
                ..HoldConfirmSpec::default()
            },
            move |c| hold_charge.set(c),
        );

        let guard = guarded_switch_view(
            "guarded_ignition",
            (120.0, 148.0),
            GuardedSwitchSpec {
                label: "IGNITION".into(),
                cover_open: guard_open.get(),
                engaged: guard_engaged.get(),
            },
            move |open, engaged| {
                guard_open.set(open);
                guard_engaged.set(engaged);
            },
        );

        let reset_btn = button("Reset Interlocks")
            .on_click(move || {
                slide_prog.set(0.0);
                slide_confirmed.set(false);
                hold_charge.set(0.0);
                guard_open.set(false);
                guard_engaged.set(false);
                jog_val.set(0.0);
            })
            .background(Color::rgba(0.18, 0.20, 0.25, 1.0))
            .foreground(Color::rgba(0.92, 0.94, 0.98, 1.0));

        let status = format!(
            "Jog {:+.1}  |  Source: {}  |  Code: {}  |  Slide: {}  |  Purge: {:.0}%  |  Ignition: {}",
            jog_val.get(),
            active_src,
            code_str,
            if slide_confirmed.get() { "UNLOCKED" } else { "LOCKED" },
            hold_charge.get() * 100.0,
            if guard_engaged.get() {
                "ENGAGED"
            } else if guard_open.get() {
                "ARMED"
            } else {
                "SAFE"
            },
        );

        let top_row = HStack::new(16.0)
            .push(
                VStack::new(10.0)
                    .push(jog)
                    .push(slide),
            )
            .push(selector)
            .push(tumbler);

        let bottom_row = HStack::new(18.0)
            .push(hold)
            .push(guard)
            .push(
                VStack::new(10.0)
                    .push(txt!("Safety Interlocks & Tactile Detents").font_size(14.0).bold())
                    .push(
                        txt!("Click/drag the jog wheel, step the notched selector, roll tumbler drums, slide to unlock, charge the purge ring, or lift the red guard cover.")
                            .font_size(11.5)
                            .foreground(Color::rgba(0.68, 0.72, 0.78, 1.0)),
                    )
                    .push(reset_btn),
            );

        VStack::new(16.0)
            .push(
                HStack::new(12.0)
                    .push(txt!("Mechanical & Tactile Controls").font_size(19.0).bold())
                    .push(spacer())
                    .push(txt!("{}", status).font_size(11.5).foreground(theme.accent)),
            )
            .push(top_row)
            .push(bottom_row)
            .padding(20.0)
            .background(Color::rgba(0.05, 0.06, 0.08, 1.0))
            .fill_max_size()
    })
}
