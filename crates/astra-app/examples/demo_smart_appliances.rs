//! Live Demo: Everyday Appliance & Focus Metaphors
//! (Nest-Style Smart Thermostat Dial, Braun / Time-Timer Red-Wedge Focus Dial,
//! Smart Kelvin Light Dimmer, and Analog Postal/Kitchen Weigh Scale).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_smart_appliances`

use astra::prelude::*;
use astra::ui_widgets::smart_appliances::{
    analog_scale_view, kelvin_dimmer_view, thermostat_dial_view, time_timer_view, AnalogScaleSpec,
    KelvinDimmerSpec, ThermostatSpec, TimeTimerSpec,
};
use astra_app::{run_app, AppConfig};

fn main() {
    let target_c = signal(23.0_f32);
    let timer_mins = signal(25.0_f32);
    let brightness = signal(0.78_f32);
    let kelvin = signal(3200.0_f32);
    let grams = signal(420.0_f32);

    let cfg = AppConfig::default()
        .title("Astra UI — Smart Appliances & Focus Timers")
        .size(940.0, 440.0);

    run_app(cfg, move || {
        let theme = ThemeTokens::dark();

        let thermo = thermostat_dial_view(
            "smart_thermostat",
            (210.0, 220.0),
            ThermostatSpec {
                target_c: target_c.get(),
                ..ThermostatSpec::default()
            },
            move |t| target_c.set(t),
        );

        let timer = time_timer_view(
            "focus_time_timer",
            (210.0, 220.0),
            TimeTimerSpec {
                minutes: timer_mins.get(),
                ..TimeTimerSpec::default()
            },
            move |m| timer_mins.set(m),
        );

        let dimmer = kelvin_dimmer_view(
            "kelvin_dimmer",
            (210.0, 220.0),
            KelvinDimmerSpec {
                brightness: brightness.get(),
                kelvin: kelvin.get(),
                ..KelvinDimmerSpec::default()
            },
            move |b, k| {
                brightness.set(b);
                kelvin.set(k);
            },
        );

        let scale = analog_scale_view(
            "postal_scale",
            (210.0, 220.0),
            AnalogScaleSpec {
                grams: grams.get(),
                ..AnalogScaleSpec::default()
            },
            move |g| grams.set(g),
        );

        let tare_btn = button("Tare Scale (0 g)")
            .on_click(move || grams.set(0.0))
            .background(Color::rgba(0.18, 0.22, 0.26, 1.0))
            .foreground(Color::rgba(0.96, 0.97, 0.99, 1.0));

        let status = format!(
            "Target {:.1}°C  |  Timer {:.0}m  |  Lamp {:.0}% ({:.0}K)  |  Scale {:.0}g",
            target_c.get(),
            timer_mins.get(),
            brightness.get() * 100.0,
            kelvin.get(),
            grams.get()
        );

        VStack::new(16.0)
            .push(
                HStack::new(12.0)
                    .push(txt!("Smart Appliances & Focus Timers").font_size(19.0).bold())
                    .push(spacer())
                    .push(txt!("{}", status).font_size(11.5).foreground(theme.accent)),
            )
            .push(
                HStack::new(16.0)
                    .push(thermo)
                    .push(timer)
                    .push(dimmer)
                    .push(scale),
            )
            .push(
                HStack::new(12.0)
                    .push(tare_btn)
                    .push(
                        txt!("Drag or scroll any instrument: adjust target °C, set focus minutes, dim/shift Kelvin, or weigh & tare.")
                            .font_size(11.5)
                            .foreground(Color::rgba(0.76, 0.80, 0.86, 1.0)),
                    ),
            )
            .padding(20.0)
            .background(Color::rgba(0.04, 0.05, 0.07, 1.0))
            .fill_max_size()
    })
}
