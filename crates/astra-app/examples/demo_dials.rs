//! Live Demo: Analog Dual-Scale Dial Indicator & Music-Software Rotary Dials (RC-20 Style).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_dials`

use astra::prelude::*;
use astra::ui_widgets::dials::{
    music_dial_view, paint_analog_dial, AnalogDialSpec, MusicDialSpec,
};
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};

fn main() {
    let pressure_psi = signal(135.0_f32);
    let tone = signal(0.68_f32);
    let rate = signal(0.42_f32);
    let mix = signal(0.75_f32);
    let follow = signal(0.30_f32);
    let duck = signal(0.55_f32);
    let dropouts = signal(0.22_f32);

    let noise = signal(0.28_f32);
    let wobble = signal(0.45_f32);
    let distort = signal(0.62_f32);
    let digital = signal(0.38_f32);
    let space = signal(0.52_f32);
    let magnetic = signal(0.70_f32);

    let cfg = AppConfig::default()
        .title("Astra UI — Analog Dial Indicator & Music Rotary Dials")
        .size(980.0, 560.0);

    run_app(cfg, move || {
        let theme = ThemeTokens::dark();
        let psi = pressure_psi.get();
        let kpa = psi * 6.894_76;

        let gauge_canvas = canvas_view("analog_pressure_gauge", 260.0, 260.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_analog_dial(
                &mut ctx,
                &AnalogDialSpec {
                    value: psi,
                    ..AnalogDialSpec::default()
                },
            );
        });

        let mini_row = HStack::new(14.0)
            .push(music_dial_view(
                "dial_tone",
                76.0,
                MusicDialSpec::arc("TONE", tone.get(), Color::rgba(0.92, 0.30, 0.24, 1.0))
                    .bipolar(true),
                move |v| tone.set(v),
            ))
            .push(music_dial_view(
                "dial_rate",
                76.0,
                MusicDialSpec::arc("RATE", rate.get(), Color::rgba(0.96, 0.62, 0.16, 1.0)),
                move |v| rate.set(v),
            ))
            .push(music_dial_view(
                "dial_mix",
                76.0,
                MusicDialSpec::arc("MIX", mix.get(), Color::rgba(0.94, 0.88, 0.42, 1.0)),
                move |v| mix.set(v),
            ))
            .push(music_dial_view(
                "dial_follow",
                76.0,
                MusicDialSpec::arc("FOLLOW", follow.get(), Color::rgba(0.86, 0.32, 0.30, 1.0)),
                move |v| follow.set(v),
            ))
            .push(music_dial_view(
                "dial_duck",
                76.0,
                MusicDialSpec::arc("DUCK", duck.get(), Color::rgba(0.45, 0.84, 0.72, 1.0)),
                move |v| duck.set(v),
            ))
            .push(music_dial_view(
                "dial_dropouts",
                76.0,
                MusicDialSpec::arc("DROPOUTS", dropouts.get(), Color::rgba(0.66, 0.74, 0.86, 1.0)),
                move |v| dropouts.set(v),
            ));

        let macro_row = HStack::new(18.0)
            .push(music_dial_view(
                "knob_noise",
                88.0,
                MusicDialSpec::hardware("NOISE", noise.get(), Color::rgba(0.54, 0.74, 0.96, 1.0)),
                move |v| noise.set(v),
            ))
            .push(music_dial_view(
                "knob_wobble",
                88.0,
                MusicDialSpec::hardware("WOBBLE", wobble.get(), Color::rgba(0.96, 0.62, 0.16, 1.0)),
                move |v| wobble.set(v),
            ))
            .push(music_dial_view(
                "knob_distort",
                88.0,
                MusicDialSpec::hardware("DISTORT", distort.get(), Color::rgba(0.94, 0.88, 0.42, 1.0)),
                move |v| distort.set(v),
            ))
            .push(music_dial_view(
                "knob_digital",
                88.0,
                MusicDialSpec::hardware("DIGITAL", digital.get(), Color::rgba(0.86, 0.88, 0.92, 1.0)),
                move |v| digital.set(v),
            ))
            .push(music_dial_view(
                "knob_space",
                88.0,
                MusicDialSpec::hardware("SPACE", space.get(), Color::rgba(0.45, 0.84, 0.72, 1.0)),
                move |v| space.set(v),
            ))
            .push(music_dial_view(
                "knob_magnetic",
                88.0,
                MusicDialSpec::hardware("MAGNETIC", magnetic.get(), Color::rgba(0.62, 0.78, 0.96, 1.0)),
                move |v| magnetic.set(v),
            ));

        let gauge_col = VStack::new(10.0)
            .push(txt!("Analog Pressure Gauge").font_size(14.0).semibold())
            .push(gauge_canvas)
            .push(txt!("{psi:.0} psi  /  {kpa:.0} kPa").font_size(12.5).muted())
            .push(slider_bind(pressure_psi, 0.0, 300.0).width(240.0));

        let music_col = VStack::new(14.0)
            .push(txt!("Music Plugin Dials (Drag vertically or scroll wheel)").font_size(14.0).semibold())
            .push(mini_row)
            .push(txt!("Hardware Macro Knobs").font_size(13.0).semibold())
            .push(macro_row);

        VStack::new(14.0)
            .push(txt!("Analog Dial Indicator & Music Rotary Dials").font_size(19.0).bold())
            .push(HStack::new(24.0).push(gauge_col).push(music_col))
            .pad(20.0)
            .background(theme.background)
    });
}
