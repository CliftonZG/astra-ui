//! Live Demo: Scientific Plots, Data Visualization & Domain Calculators.
//!
//! Combines `sci_plot` (formula plotting, scatter regression, histograms),
//! `data_viz` (bar/line/donut charts), and `ui_widgets::domain` (finance,
//! clinical vitals, and music theory).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_sci_finance_viz`

use astra::prelude::*;
use astra::ui_widgets::data_viz::{bar_chart_themed, donut_chart, line_chart};
use astra::ui_widgets::domain::{clinical, finance, music_theory};
use astra::ui_widgets::sci_plot::{
    function_plot_view, histogram_plot_view, scatter_regression_view, DataPoint, FunctionSeries,
    PlotBounds,
};
use astra_app::{run_app, AppConfig};
use astra_style_layout::{Color, ThemeTokens};

fn main() {
    let freq = signal(1.0_f64);
    let years = signal(10.0_f64);
    let midi_note = signal(69_u8);

    let cfg = AppConfig::default()
        .title("Astra UI — Scientific Plots, Finance & Domain Visualization")
        .size(1120.0, 680.0);

    run_app(cfg, move || {
        let theme = ThemeTokens::dark();
        let f = freq.get();
        let y = years.get();
        let note = midi_note.get();

        let controls = HStack::new(8.0)
            .push(
                button("Freq -")
                    .style(ButtonStyle::Secondary)
                    .on_click(move || freq.update(|v| *v = (*v - 0.5).clamp(0.5, 4.0))),
            )
            .push(
                button("Freq +")
                    .style(ButtonStyle::Primary)
                    .on_click(move || freq.update(|v| *v = (*v + 0.5).clamp(0.5, 4.0))),
            )
            .push(
                button("Horizon +5y")
                    .style(ButtonStyle::Secondary)
                    .on_click(move || years.update(|v| *v = (*v + 5.0).min(40.0))),
            )
            .push(
                button("MIDI +1")
                    .style(ButtonStyle::Ghost)
                    .on_click(move || midi_note.update(|n| *n = (*n).saturating_add(1).min(96))),
            );

        let expr_sin = format!("sin(x * {f:.1})");
        let expr_cos = format!("0.6 * cos(x * {f:.1})");
        let fn_plot = function_plot_view(
            &theme,
            "sci_fn_live",
            440.0,
            210.0,
            PlotBounds::new(-std::f64::consts::TAU, std::f64::consts::TAU, -1.4, 1.4),
            vec![
                FunctionSeries::new(&expr_sin, &expr_sin, Color::rgba(0.32, 0.72, 0.98, 1.0)),
                FunctionSeries::new(&expr_cos, &expr_cos, Color::rgba(0.98, 0.62, 0.24, 1.0)),
            ],
        );

        let scatter = scatter_regression_view(
            &theme,
            "sci_scatter_live",
            310.0,
            210.0,
            "Latency vs Load (OLS)",
            vec![
                DataPoint { x: 1.0, y: 12.0, err_y: 1.2 },
                DataPoint { x: 2.0, y: 19.5, err_y: 1.5 },
                DataPoint { x: 3.0, y: 27.0, err_y: 1.8 },
                DataPoint { x: 4.0, y: 38.2, err_y: 2.0 },
                DataPoint { x: 5.0, y: 46.8, err_y: 2.1 },
                DataPoint { x: 6.0, y: 58.1, err_y: 2.4 },
            ],
        );

        let hist = histogram_plot_view(
            &theme,
            "sci_hist_live",
            310.0,
            210.0,
            "Frame-Time Distribution",
            vec![15.2, 16.0, 16.1, 16.4, 16.6, 16.8, 17.2, 18.5, 16.3, 15.9, 16.7, 17.0],
            6,
        );

        let future_val = finance::compound_value(10_000.0, 0.07, 12, y);
        let mortgage = finance::monthly_payment(450_000.0, 0.062, 360);
        let bmi_val = clinical::bmi(72.0, 1.76).unwrap_or(0.0);
        let map_val = clinical::mean_arterial_pressure(118.0, 76.0);
        let note_name = music_theory::midi_to_name(note);
        let note_hz = music_theory::midi_to_hz(note);

        let domain_cards = HStack::new(10.0)
            .push(
                container(
                    VStack::new(4.0)
                        .push(Text::new("Finance Domain").font_size(13.0))
                        .push(Text::new(format!("$10k @ 7% ({y:.0}y): ${future_val:.0}")).font_size(12.0))
                        .push(Text::new(format!("$450k Mortgage: ${mortgage:.0}/mo")).font_size(12.0)),
                )
                .pad(12.0)
                .rounded(10.0)
                .background(theme.surface),
            )
            .push(
                container(
                    VStack::new(4.0)
                        .push(Text::new("Clinical Vitals").font_size(13.0))
                        .push(Text::new(format!("BMI (72kg, 1.76m): {bmi_val:.1}")).font_size(12.0))
                        .push(Text::new(format!("MAP (118/76): {map_val:.1} mmHg")).font_size(12.0)),
                )
                .pad(12.0)
                .rounded(10.0)
                .background(theme.surface),
            )
            .push(
                container(
                    VStack::new(4.0)
                        .push(Text::new("Music Theory").font_size(13.0))
                        .push(Text::new(format!("MIDI #{note} ({note_name}): {note_hz:.2} Hz")).font_size(12.0))
                        .push(Text::new("12-TET Equal Temperament").font_size(11.0)),
                )
                .pad(12.0)
                .rounded(10.0)
                .background(theme.surface),
            );

        let charts_row = HStack::new(12.0)
            .push(bar_chart_themed(
                &theme,
                "Quarterly Throughput",
                300.0,
                130.0,
                &[("Q1", 42.0), ("Q2", 58.0), ("Q3", 74.0), ("Q4", 91.0)],
                Color::rgba(0.30, 0.68, 0.98, 1.0),
            ))
            .push(line_chart(
                "Memory (MB)",
                280.0,
                130.0,
                &[18.0, 21.0, 20.5, 24.0, 23.0, 26.5],
                Color::rgba(0.28, 0.86, 0.56, 1.0),
            ))
            .push(donut_chart(
                "Render Budget",
                130.0,
                22.0,
                &[
                    (52.0, Color::rgba(0.30, 0.68, 0.98, 1.0)),
                    (28.0, Color::rgba(0.96, 0.64, 0.24, 1.0)),
                    (20.0, Color::rgba(0.32, 0.84, 0.56, 1.0)),
                ],
            ));

        VStack::new(12.0)
            .push(Text::new("Scientific Plots • Data Visualization • Domain Engines").font_size(15.0))
            .push(controls)
            .push(HStack::new(12.0).push(fn_plot).push(scatter).push(hist))
            .push(domain_cards)
            .push(charts_row)
            .pad(16.0)
    });
}
