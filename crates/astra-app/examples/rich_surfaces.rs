//! Visual showcase exercising Astra's rich surface primitives:
//! squircle cards, top-edge specular borders, inset inner shadows,
//! multi-stop Oklab linear gradients, 36-segment conic sweeps, procedural
//! film grain, arbitrary vector paths, and jitter-free tabular readouts.
//!
//! Run with:
//! `cargo run -p astra-app --example rich_surfaces`

use astra::prelude::*;
use astra::ui_widgets::rich_surface::{
    conic_panel, multi_gradient_panel, specular_card, squircle_surface, tabular_text,
    vector_path_stroke,
};
use astra_app::{run_app, AppConfig};
use astra_render::{ColorRgba, GradientStop, StrokeCap, StrokeJoin, VectorPath};

fn main() {
    let counter = signal(1024_i32);

    let cfg = AppConfig::default()
        .title("Astra UI — Rich Surfaces")
        .size(680.0, 420.0);

    run_app(cfg, move || {
        let stops = vec![
            GradientStop::new(
                0.0,
                ColorRgba {
                    r: 0.16,
                    g: 0.52,
                    b: 0.98,
                    a: 1.0,
                },
            ),
            GradientStop::new(
                0.5,
                ColorRgba {
                    r: 0.62,
                    g: 0.34,
                    b: 0.96,
                    a: 1.0,
                },
            ),
            GradientStop::new(
                1.0,
                ColorRgba {
                    r: 0.98,
                    g: 0.48,
                    b: 0.22,
                    a: 1.0,
                },
            ),
        ];

        let mut spark = VectorPath::new();
        spark
            .move_to(8.0, 38.0)
            .cubic_to(36.0, 6.0, 62.0, 46.0, 92.0, 18.0)
            .cubic_to(118.0, 4.0, 140.0, 30.0, 168.0, 10.0);

        let card_body = VStack::new(10.0)
            .push(Text::new("Specular Squircle Card").font_size(16.0).bold())
            .push(
                tabular_text(format!("{} ops/s", counter.get()))
                    .text_size(22.0)
                    .color([0.45, 0.85, 1.0, 1.0]),
            )
            .push(
                button(" +64 ")
                    .style(ButtonStyle::Primary)
                    .on_click(move || counter.update(|n| *n += 64)),
            )
            .pad(20.0);

        let top_row = HStack::new(16.0)
            .push(specular_card(
                280.0,
                148.0,
                18.0,
                [0.09, 0.10, 0.13, 1.0],
                [1.0, 1.0, 1.0, 0.22],
                [1.0, 1.0, 1.0, 0.06],
                0.03,
                card_body,
            ))
            .push(conic_panel(148.0, 148.0, 74.0, -90.0, stops.clone()));

        let bottom_row = HStack::new(16.0)
            .push(multi_gradient_panel(280.0, 110.0, 16.0, 15.0, stops))
            .push(squircle_surface(
                188.0,
                110.0,
                18.0,
                0.7,
                [0.10, 0.12, 0.15, 1.0],
                vector_path_stroke(
                    188.0,
                    60.0,
                    spark,
                    2.5,
                    StrokeCap::Round,
                    StrokeJoin::Round,
                    [0.30, 0.90, 0.78, 1.0],
                )
                .pad(10.0),
            ));

        VStack::new(20.0)
            .push(
                Text::new("Oklab Gradients • Squircle SDF • Grain • Vector Paths")
                    .font_size(14.0)
                    .muted(),
            )
            .push(top_row)
            .push(bottom_row)
            .pad(28.0)
    });
}
