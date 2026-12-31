//! Live Demo: Analog Time, Desk & Environmental Instruments
//! (Chronograph Watch Face, 24h Radial Sleep/Time-Range Ring, Retro Nixie Tubes,
//! 5x7 Dot-Matrix LED Marquee, and Liquid Column Thermometer Gauge).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_desk_instruments`

use astra::prelude::*;
use astra::ui_widgets::desk_instruments::{
    chronograph_view, liquid_column_view, paint_dot_matrix_marquee, paint_nixie_display,
    radial_time_range_view, ChronographSpec, DotMatrixSpec, LiquidColumnSpec, NixieSpec,
    RadialTimeRangeSpec,
};
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};

fn main() {
    let total_secs = signal(10.0 * 3600.0 + 10.0 * 60.0 + 32.0_f32);
    let sleep_start = signal(23.0_f32);
    let sleep_end = signal(7.0_f32);
    let temp_c = signal(24.5_f32);
    let scroll_col = signal(0_usize);

    let cfg = AppConfig::default()
        .title("Astra UI — Analog Time, Desk & Environmental Instruments")
        .size(960.0, 560.0);

    run_app(cfg, move || {
        let theme = ThemeTokens::dark();
        let secs = total_secs.get().rem_euclid(86_400.0);
        let h = (secs / 3600.0).floor();
        let m = ((secs % 3600.0) / 60.0).floor();
        let s = secs % 60.0;

        let chrono = chronograph_view(
            "chrono_watch",
            (220.0, 220.0),
            ChronographSpec {
                hours: h,
                minutes: m,
                seconds: s,
                chrono_mins: (m % 30.0),
                ..ChronographSpec::default()
            },
            move |delta| total_secs.set((total_secs.get() + delta).rem_euclid(86_400.0)),
        );

        let radial = radial_time_range_view(
            "radial_sleep_ring",
            (220.0, 220.0),
            RadialTimeRangeSpec {
                label: "SLEEP WINDOW".into(),
                start_hour: sleep_start.get(),
                end_hour: sleep_end.get(),
                ..RadialTimeRangeSpec::default()
            },
            move |st, en| {
                sleep_start.set(st);
                sleep_end.set(en);
            },
        );

        let thermo = liquid_column_view(
            "liquid_thermo",
            (96.0, 220.0),
            LiquidColumnSpec {
                label: "LAB TEMP".into(),
                value: temp_c.get(),
                ..LiquidColumnSpec::default()
            },
            move |v| temp_c.set(v),
        );

        let nixie_txt = format!("{:02}:{:02}:{:02}", h as u32, m as u32, s as u32);
        let nixie = canvas_view("nixie_clock", 330.0, 82.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_nixie_display(
                &mut ctx,
                &NixieSpec {
                    text: nixie_txt.clone(),
                    ..NixieSpec::default()
                },
            );
        });

        let marquee_txt = format!("ASTRA DESK {:02.0}C  SLEEP {:02.0}-{:02.0}  ", temp_c.get(), sleep_start.get(), sleep_end.get());
        let sc = scroll_col.get();
        let marquee = canvas_view("dot_matrix_ticker", 330.0, 64.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_dot_matrix_marquee(
                &mut ctx,
                &DotMatrixSpec {
                    text: marquee_txt.clone(),
                    scroll_col: sc,
                    ..DotMatrixSpec::default()
                },
            );
        });

        let step_ticker_btn = button("Scroll Ticker >>")
            .on_click(move || scroll_col.set(scroll_col.get() + 4))
            .background(Color::rgba(0.18, 0.20, 0.25, 1.0))
            .foreground(Color::rgba(0.95, 0.96, 0.98, 1.0));

        let step_clock_btn = button("+15s Watch")
            .on_click(move || total_secs.set((total_secs.get() + 15.0).rem_euclid(86_400.0)))
            .background(Color::rgba(0.18, 0.20, 0.25, 1.0))
            .foreground(Color::rgba(0.95, 0.96, 0.98, 1.0));

        let status = format!(
            "Time {:02}:{:02}:{:02}  |  Temp {:.1}°C  |  Window {:02.0}:00–{:02.0}:00",
            h as u32,
            m as u32,
            s as u32,
            temp_c.get(),
            sleep_start.get(),
            sleep_end.get()
        );

        let top_row = HStack::new(16.0)
            .push(chrono)
            .push(radial)
            .push(thermo)
            .push(
                VStack::new(12.0)
                    .push(nixie)
                    .push(marquee)
                    .push(
                        HStack::new(10.0)
                            .push(step_clock_btn)
                            .push(step_ticker_btn),
                    ),
            );

        VStack::new(16.0)
            .push(
                HStack::new(12.0)
                    .push(txt!("Analog Time & Desk Instruments").font_size(19.0).bold())
                    .push(spacer())
                    .push(txt!("{}", status).font_size(11.5).foreground(theme.accent)),
            )
            .push(top_row)
            .push(
                txt!("Click/scroll the chronograph, drag the 24h sleep ring handles, drag the liquid thermometer column, or step the Nixie & LED ticker.")
                    .font_size(11.5)
                    .foreground(Color::rgba(0.68, 0.72, 0.78, 1.0)),
            )
            .padding(20.0)
            .background(Color::rgba(0.04, 0.05, 0.07, 1.0))
            .fill_max_size()
    })
}
