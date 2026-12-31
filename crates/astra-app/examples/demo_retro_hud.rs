//! Live Demo: Retro Media, Scope & Gaming HUD Metaphors
//! (Cassette Tape Transport, CRT Oscilloscope / XY Lissajous Scope,
//! Virtual 8-Way Arcade Fightstick + Buttons, and Tactical HUD Damage-Lag Bar).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_retro_hud`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra::ui_widgets::retro_hud::{
    arcade_stick_view, cassette_transport_view, oscilloscope_view, paint_tactical_hud_bar,
    ArcadeStickSpec, CassetteTransportSpec, OscilloscopeSpec, TacticalHudSpec,
};
use astra_app::{run_app, AppConfig};

fn main() {
    let tape_pos = signal(0.38_f32);
    let lissajous = signal(true);
    let phase = signal(0.75_f32);
    let stick_x = signal(0.0_f32);
    let stick_y = signal(0.0_f32);
    let buttons = signal([false, true, false, false]);
    let shield = signal(0.62_f32);
    let shield_lag = signal(0.84_f32);

    let cfg = AppConfig::default()
        .title("Astra UI — Retro Media, Scope & Gaming HUD")
        .size(900.0, 520.0);

    run_app(cfg, move || {
        let theme = ThemeTokens::dark();
        let btns = buttons.get();

        let cassette = cassette_transport_view(
            "cassette_deck",
            (320.0, 168.0),
            CassetteTransportSpec {
                progress: tape_pos.get(),
                ..CassetteTransportSpec::default()
            },
            move |p| tape_pos.set(p),
        );

        let scope = oscilloscope_view(
            "crt_scope",
            (320.0, 168.0),
            OscilloscopeSpec {
                lissajous: lissajous.get(),
                phase: phase.get(),
                freq_ratio: 2.0 + tape_pos.get() * 3.0,
                ..OscilloscopeSpec::default()
            },
            move |lis, ph| {
                lissajous.set(lis);
                phase.set(ph);
            },
        );

        let stick = arcade_stick_view(
            "arcade_fightstick",
            (320.0, 164.0),
            ArcadeStickSpec {
                stick_x: stick_x.get(),
                stick_y: stick_y.get(),
                buttons: btns,
            },
            move |x, y, b| {
                stick_x.set(x);
                stick_y.set(y);
                buttons.set(b);
            },
        );

        let cur_shield = shield.get();
        let cur_lag = shield_lag.get();
        let hud_bar = canvas_view("tactical_shield_bar", 320.0, 58.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_tactical_hud_bar(
                &mut ctx,
                &TacticalHudSpec {
                    value: cur_shield,
                    lag_value: cur_lag,
                    ..TacticalHudSpec::default()
                },
            );
        });

        let hit_btn = button("Take Hit (-15%)")
            .on_click(move || {
                let prev = shield.get();
                shield_lag.set(prev.max(shield_lag.get()));
                shield.set((prev - 0.15).max(0.0));
            })
            .background(Color::rgba(0.32, 0.12, 0.12, 1.0))
            .foreground(Color::rgba(1.0, 0.72, 0.72, 1.0));

        let recharge_btn = button("Recharge Shield")
            .on_click(move || {
                shield.set(1.0);
                shield_lag.set(1.0);
            })
            .background(Color::rgba(0.12, 0.24, 0.30, 1.0))
            .foreground(Color::rgba(0.45, 0.94, 1.0, 1.0));

        let status = format!(
            "Tape {:03}  |  Scope: {}  |  Stick ({:+.1}, {:+.1})  |  Shield {:.0}%",
            (tape_pos.get() * 999.0).round() as u32,
            if lissajous.get() { "XY" } else { "WAVE" },
            stick_x.get(),
            stick_y.get(),
            cur_shield * 100.0
        );

        VStack::new(16.0)
            .push(
                HStack::new(12.0)
                    .push(txt!("Retro Media, Scope & Gaming HUD").font_size(19.0).bold())
                    .push(spacer())
                    .push(txt!("{}", status).font_size(11.5).foreground(theme.accent)),
            )
            .push(
                HStack::new(18.0)
                    .push(cassette)
                    .push(scope),
            )
            .push(
                HStack::new(18.0)
                    .push(stick)
                    .push(
                        VStack::new(12.0)
                            .push(hud_bar)
                            .push(
                                HStack::new(10.0)
                                    .push(hit_btn)
                                    .push(recharge_btn),
                            )
                            .push(
                                txt!("Scrub cassette reels, click scope to toggle XY/Wave, drag fightstick or toggle A/B/X/Y.")
                                    .font_size(11.0)
                                    .foreground(Color::rgba(0.68, 0.72, 0.78, 1.0)),
                            ),
                    ),
            )
            .padding(20.0)
            .background(Color::rgba(0.04, 0.05, 0.07, 1.0))
            .fill_max_size()
    })
}
