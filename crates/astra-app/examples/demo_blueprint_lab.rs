//! Live Demo: Declarative UI Blueprints & Lab Simulation Controls.
//!
//! Switch between compact 10-line blueprint specs compiled live via
//! `compile_blueprint` alongside `sim_transport_bar` and `param_deck`.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_blueprint_lab`

use astra::prelude::*;
use astra::ui_widgets::blueprint::compile_blueprint;
use astra::ui_widgets::lab_controls::{param_deck, sim_transport_bar};
use astra_app::{run_app, AppConfig};
use astra_style_layout::ThemeTokens;

const SPEC_FIELD_SCIENCE: &str = r#"
col 10
  title Field Science Console
  card Telemetry
    row 12
      kpi Altitude | 2,410 m | +18 m
      kpi Wind | 14.2 kt | NW
      btn Sync | sync_now
  plot sin(x) * 0.8 | -6.28..6.28 | -1.2..1.2
  map 1.35,103.82,Singapore -> 13.76,100.50,Bangkok
"#;

const SPEC_MISSION_CONTROL: &str = r#"
col 10
  title Orbital Lab Console
  card Propulsion
    row 12
      kpi Delta-V | 3,120 m/s | Nominal
      kpi Cabin | 21.4 C | 101 kPa
  plot cos(x * 2.0) | -3.14..3.14 | -1.2..1.2
  osk pin
"#;

fn main() {
    let preset = signal(0_u8);
    let running = signal(true);
    let sim_time = signal(12.4_f64);
    let speed = signal(1.0_f32);

    let cfg = AppConfig::default()
        .title("Astra UI — Blueprint Compiler & Lab Controls Demo")
        .size(980.0, 800.0);

    run_app(cfg, move || {
        let theme = ThemeTokens::dark();
        let active_preset = preset.get();
        let is_running = running.get();
        let t = sim_time.get();
        let spd = f64::from(speed.get());

        let controls = HStack::new(8.0)
            .push(
                button("Field Science Blueprint")
                    .style(if active_preset == 0 { ButtonStyle::Primary } else { ButtonStyle::Ghost })
                    .selected(active_preset == 0)
                    .on_click(move || preset.set(0)),
            )
            .push(
                button("Orbital Lab Blueprint")
                    .style(if active_preset == 1 { ButtonStyle::Primary } else { ButtonStyle::Ghost })
                    .selected(active_preset == 1)
                    .on_click(move || preset.set(1)),
            )
            .push(switch_bind("Running", running))
            .push(
                button("Step +0.5s")
                    .style(ButtonStyle::Secondary)
                    .on_click(move || sim_time.update(|v| *v += 0.5 * f64::from(speed.get()))),
            )
            .push(txt!("Speed {:.1}x", spd).font_size(11.5).muted())
            .push(slider_bind(speed, 0.2, 4.0).width(140.0));

        let transport = sim_transport_bar(&theme, "lab_sim", is_running, spd, t);
        let deck = param_deck(
            &theme,
            "Simulation Parameters",
            VStack::new(6.0)
                .push(Text::new(format!("State: {}", if is_running { "Running" } else { "Paused" })).font_size(12.0))
                .push(Text::new(format!("Sim Time: {t:.2}s @ {spd:.1}x")).font_size(12.0)),
        );

        let spec = if active_preset == 0 {
            SPEC_FIELD_SCIENCE
        } else {
            SPEC_MISSION_CONTROL
        };
        let mut next_id = 5000_u64;
        let compiled = compile_blueprint(&theme, spec, &mut next_id);

        VStack::new(12.0)
            .push(Text::new("Blueprint DSL Compiler • Lab Transport Bar • Parameter Deck").font_size(15.0))
            .push(controls)
            .push(HStack::new(12.0).push(transport).push(deck))
            .push(compiled)
            .pad(16.0)
    });
}
