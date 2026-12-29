//! Live Demo: Overlay HUD Telemetry, Custom Shaders & Media / SVG Views.
//!
//! Inject simulated frame spikes into the `FrametimeHistory` sparkline, step
//! custom shader uniforms (`ambient_mesh_shader`, `specular_sheen_card`), and
//! toggle `video_hero` playback alongside vector `svg_view`.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_overlay_shaders_media`

use astra::prelude::*;
use astra::ui_widgets::media::{svg_view, video_hero};
use astra::ui_widgets::overlay_hud::{
    crosshair_overlay, fps_hud_pill, frametime_sparkline, gaming_telemetry_bar, hud_toast,
    FrametimeHistory,
};
use astra::ui_widgets::shaders::{ambient_mesh_shader, specular_sheen_card};
use astra_app::{run_app, AppConfig};
use astra_style_layout::{Color, ThemeTokens};
use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let mut initial_hist = FrametimeHistory::<60>::new();
    for ms in [15.8, 16.2, 16.5, 16.1, 17.4, 16.0, 15.9, 16.3, 16.7, 16.2] {
        initial_hist.push_ms(ms);
    }
    let history = Rc::new(RefCell::new(initial_hist));
    let elapsed = signal(1.2_f32);
    let playing = signal(true);
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Overlay HUD, Shaders & Media Demo")
        .size(1040.0, 660.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let t = elapsed.get();
        let is_playing = playing.get();

        let hist = *history.borrow();
        let fps = hist.avg_fps();
        let p1 = hist.p1_low_fps();
        let latest = hist.latest_ms().unwrap_or(16.6);
        let p99 = hist.p99_ms();

        let controls = HStack::new(8.0)
            .push(button("Push 16ms Frame").style(ButtonStyle::Secondary).on_click({
                let history = Rc::clone(&history);
                move || {
                    history.borrow_mut().push_ms(16.2);
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Inject 34ms Spike").style(ButtonStyle::Primary).on_click({
                let history = Rc::clone(&history);
                move || {
                    history.borrow_mut().push_ms(34.0);
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Step Shader +0.4s").style(ButtonStyle::Secondary).on_click(move || {
                elapsed.update(|v| *v += 0.4);
            }));

        let hud_row = HStack::new(12.0)
            .push(fps_hud_pill(&theme, fps, p1, latest))
            .push(gaming_telemetry_bar(&theme, fps, p1, latest * 0.6, p99, 1_420.0))
            .push(crosshair_overlay("hud_crosshair", 28.0, 5.0, 2.0, Color::rgba(0.32, 0.96, 0.62, 0.95)));

        let spark = frametime_sparkline("hud_spark_live", 460.0, 96.0, &hist, Color::rgba(0.36, 0.78, 1.0, 1.0));
        let toast = hud_toast(
            &theme,
            "Frame Pacing Active",
            "Live 60-sample ring buffer + p99 telemetry",
            Color::rgba(0.32, 0.84, 0.58, 1.0),
        );

        let shader_row = HStack::new(12.0)
            .push(specular_sheen_card(
                "sheen_card_live",
                300.0,
                140.0,
                [(t * 0.25).sin() * 0.35 + 0.5, 0.45],
                Color::rgba(0.36, 0.72, 1.0, 1.0),
                VStack::new(6.0)
                    .push(Text::new("Specular Sheen Shader").font_size(14.0))
                    .push(Text::new(format!("Uniform time: {t:.1}s")).font_size(12.0))
                    .pad(14.0),
            ))
            .push(ambient_mesh_shader(
                "mesh_shader_live",
                320.0,
                140.0,
                t,
                [
                    Color::rgba(0.18, 0.36, 0.92, 1.0),
                    Color::rgba(0.64, 0.22, 0.86, 1.0),
                    Color::rgba(0.12, 0.78, 0.68, 1.0),
                ],
            ))
            .push(svg_view(
                "svg_star_live",
                140.0,
                140.0,
                "M 70 14 L 86 52 L 126 56 L 96 84 L 104 124 L 70 104 L 36 124 L 44 84 L 14 56 L 54 52 Z",
                2.5,
                Color::rgba(0.98, 0.78, 0.26, 1.0),
            ));

        let hero = video_hero(
            &theme,
            1,
            460.0,
            150.0,
            is_playing,
            move || playing.update(|p| *p = !*p),
            Text::new(if is_playing { "Video Surface: Playing" } else { "Video Surface: Paused" })
                .font_size(13.0),
        );

        VStack::new(12.0)
            .push(Text::new("Overlay HUD Telemetry • Custom Shaders • Video Hero & SVG").font_size(15.0))
            .push(controls)
            .push(hud_row)
            .push(HStack::new(12.0).push(spark).push(toast))
            .push(shader_row)
            .push(hero)
            .pad(16.0)
    });
}
