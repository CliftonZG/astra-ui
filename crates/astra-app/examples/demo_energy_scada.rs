//! Live Demo: Home Energy, SCADA & Industrial Mimic Metaphors
//! (Solar Power-Flow Diagram, P&ID Pipe/Valve/Tank Mimic, Bench Digital Multimeter,
//! and Interactive 8-Bit Binary Register with Hex/Dec/ASCII Decode).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_energy_scada`

use astra::prelude::*;
use astra::ui_widgets::energy_scada::{
    binary_register_view, energy_flow_view, multimeter_view, pid_mimic_view, BinaryRegisterSpec,
    EnergyFlowSpec, MultimeterSpec, PidMimicSpec,
};
use astra_app::{run_app, AppConfig};

fn main() {
    let flow_phase = signal(0.35_f32);
    let valve_open = signal(true);
    let tank_level = signal(0.68_f32);
    let dmm_mode = signal(1_usize);
    let reg_val = signal(0x41_u8);

    let cfg = AppConfig::default()
        .title("Astra UI — Home Energy, SCADA & Industrial Mimics")
        .size(940.0, 560.0);

    run_app(cfg, move || {
        let theme = ThemeTokens::dark();
        let dmm_readings = [
            ("230.4 V~", 0.78_f32),
            ("12.48 V=", 0.62_f32),
            ("4.70 kΩ", 0.45_f32),
            ("1.85 A", 0.34_f32),
            ("50.0 Hz", 0.50_f32),
        ];
        let (reading, bar_frac) = dmm_readings[dmm_mode.get() % dmm_readings.len()];

        let energy = energy_flow_view(
            "solar_energy_flow",
            (360.0, 220.0),
            EnergyFlowSpec {
                flow_phase: flow_phase.get(),
                ..EnergyFlowSpec::default()
            },
            move || flow_phase.set((flow_phase.get() + 0.14) % 1.0),
        );

        let pid = pid_mimic_view(
            "pid_valve_tank",
            (320.0, 220.0),
            PidMimicSpec {
                valve_open: valve_open.get(),
                tank_level: tank_level.get(),
                pressure_bar: if valve_open.get() { 4.2 } else { 1.1 },
            },
            move |open, lvl| {
                valve_open.set(open);
                tank_level.set(lvl);
            },
        );

        let dmm = multimeter_view(
            "bench_multimeter",
            (180.0, 260.0),
            MultimeterSpec {
                mode_idx: dmm_mode.get(),
                reading: reading.into(),
                bar_frac,
            },
            move |m| dmm_mode.set(m),
        );

        let bin_reg = binary_register_view(
            "binary_register",
            (360.0, 102.0),
            BinaryRegisterSpec {
                value: reg_val.get(),
                ..BinaryRegisterSpec::default()
            },
            move |v| reg_val.set(v),
        );

        let status = format!(
            "Valve: {}  |  Tank: {:.0}%  |  DMM: {}  |  Reg: 0x{:02X}",
            if valve_open.get() { "OPEN" } else { "SHUT" },
            tank_level.get() * 100.0,
            reading,
            reg_val.get()
        );

        VStack::new(16.0)
            .push(
                HStack::new(12.0)
                    .push(txt!("Home Energy, SCADA & Bench Meters").font_size(19.0).bold())
                    .push(spacer())
                    .push(txt!("{}", status).font_size(11.5).foreground(theme.accent)),
            )
            .push(
                HStack::new(16.0)
                    .push(
                        VStack::new(14.0)
                            .push(
                                HStack::new(14.0)
                                    .push(energy)
                                    .push(pid),
                            )
                            .push(bin_reg),
                    )
                    .push(dmm),
            )
            .push(
                txt!("Click solar diagram to pulse flow, toggle V1 valve, flip register bits, or step DMM range.")
                    .font_size(11.5)
                    .foreground(Color::rgba(0.76, 0.80, 0.86, 1.0)),
            )
            .padding(20.0)
            .background(Color::rgba(0.04, 0.05, 0.07, 1.0))
            .fill_max_size()
    })
}
