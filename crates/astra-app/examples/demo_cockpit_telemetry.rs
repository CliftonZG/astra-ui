//! Live Demo: Aviation, Automotive & Telemetry Cockpit Metaphors
//! (Artificial Horizon / Attitude Indicator, Scrolling Compass Heading Tape,
//! Arc Tachometer with Shift-Light LEDs, and Phosphor Radar Sweep Scope).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_cockpit_telemetry`

use astra::prelude::*;
use astra::ui_widgets::cockpit_telemetry::{
    attitude_indicator_view, compass_tape_view, radar_scope_view, tachometer_view, AttitudeSpec,
    CompassTapeSpec, RadarScopeSpec, TachometerSpec,
};
use astra_app::{run_app, AppConfig};

fn main() {
    let pitch = signal(6.0_f32);
    let roll = signal(-12.0_f32);
    let heading = signal(42.0_f32);
    let rpm = signal(5400.0_f32);
    let sweep = signal(65.0_f32);

    let cfg = AppConfig::default()
        .title("Astra UI — Aviation, Automotive & Telemetry Cockpit")
        .size(920.0, 520.0);

    run_app(cfg, move || {
        let theme = ThemeTokens::dark();
        let cur_rpm = rpm.get();
        let gear = match cur_rpm as u32 {
            0..=1199 => "1",
            1200..=2699 => "2",
            2700..=4299 => "3",
            4300..=5899 => "4",
            5900..=7099 => "5",
            _ => "6",
        };
        let speed_kmh = (cur_rpm / 8000.0) * 240.0;

        let compass = compass_tape_view(
            "compass_heading_tape",
            (540.0, 56.0),
            CompassTapeSpec {
                heading_deg: heading.get(),
                bug_deg: Some(60.0),
                ..CompassTapeSpec::default()
            },
            move |h| heading.set(h),
        );

        let attitude = attitude_indicator_view(
            "attitude_horizon",
            (250.0, 240.0),
            AttitudeSpec {
                pitch_deg: pitch.get(),
                roll_deg: roll.get(),
                ..AttitudeSpec::default()
            },
            move |p, r| {
                pitch.set(p);
                roll.set(r);
            },
        );

        let tacho = tachometer_view(
            "arc_tachometer",
            (250.0, 240.0),
            TachometerSpec {
                rpm: cur_rpm,
                gear: gear.into(),
                speed_kmh,
                ..TachometerSpec::default()
            },
            move |v| rpm.set(v),
        );

        let radar = radar_scope_view(
            "phosphor_radar",
            (250.0, 240.0),
            RadarScopeSpec {
                sweep_deg: sweep.get(),
                ..RadarScopeSpec::default()
            },
            move |s| sweep.set(s),
        );

        let sweep_btn = button("Pulse Radar +30°")
            .on_click(move || sweep.set((sweep.get() + 30.0).rem_euclid(360.0)))
            .background(Color::rgba(0.14, 0.24, 0.18, 1.0))
            .foreground(Color::rgba(0.32, 0.96, 0.56, 1.0));

        let level_btn = button("Level Wings")
            .on_click(move || {
                pitch.set(0.0);
                roll.set(0.0);
            })
            .background(Color::rgba(0.18, 0.20, 0.25, 1.0))
            .foreground(Color::rgba(0.94, 0.96, 0.99, 1.0));

        let status = format!(
            "HDG {:03.0}°  |  Pitch {:+.0}° Roll {:+.0}°  |  {:.0} RPM (G{})  |  Radar {:03.0}°",
            heading.get(),
            pitch.get(),
            roll.get(),
            cur_rpm,
            gear,
            sweep.get()
        );

        VStack::new(14.0)
            .push(
                HStack::new(12.0)
                    .push(txt!("Cockpit & Telemetry Instruments").font_size(19.0).bold())
                    .push(spacer())
                    .push(txt!("{}", status).font_size(11.5).foreground(theme.accent)),
            )
            .push(
                HStack::new(12.0)
                    .push(compass)
                    .push(level_btn)
                    .push(sweep_btn),
            )
            .push(
                HStack::new(16.0)
                    .push(attitude)
                    .push(tacho)
                    .push(radar),
            )
            .push(
                txt!("Drag the attitude ball to pitch/bank, drag/scroll the heading tape or tachometer, or click/scroll the phosphor radar scope.")
                    .font_size(11.5)
                    .foreground(Color::rgba(0.68, 0.72, 0.78, 1.0)),
            )
            .padding(20.0)
            .background(Color::rgba(0.04, 0.05, 0.07, 1.0))
            .fill_max_size()
    })
}
