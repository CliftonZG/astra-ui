//! Public interactive showcase demonstrating Astra UI's core building blocks on the real
//! `astra::AstraApp` pipeline via `astra-app`:
//! - Copyable reactive signals & memos (`signal`, `memo`) with zero `.clone()`
//! - Typed closure callbacks (`on_click`, `on_slider_change`) + `ButtonStyle` presets
//! - Live `Switch`, `Checkbox`, draggable `Slider`, `ProgressBar`, and `Text` controls
//!
//! Run with:
//! `cargo run -p astra-app --example interactive_showcase`

use astra::prelude::*;
use astra_app::{run_app, AppConfig};

fn main() {
    let count = signal(0_i32);
    let doubled = memo(move || count.get() * 2);
    let notifications = signal(true);
    let compact_mode = signal(false);
    let volume = signal(0.65_f32);

    let cfg = AppConfig::default()
        .title("Astra UI — Interactive Showcase")
        .size(620.0, 440.0);

    run_app(cfg, move || {
        let spacing = if compact_mode.get() { 8.0 } else { 14.0 };
        let pct = (volume.get() * 100.0).round() as i32;

        VStack::new(spacing)
            .push(
                Text::new("Astra UI Interactive Showcase")
                    .font_size(24.0)
                    .bold(),
            )
            .push(
                Text::new(format!(
                    "Counter: {}  (doubled: {})",
                    count.get(),
                    doubled.get()
                ))
                .font_size(15.0),
            )
            .push(
                HStack::new(10.0)
                    .push(
                        button(" - ")
                            .style(ButtonStyle::Secondary)
                            .on_click(move || {
                                count.update(|n| *n -= 1);
                            }),
                    )
                    .push(
                        button(" + Increment ")
                            .style(ButtonStyle::Primary)
                            .on_click(move || count.update(|n| *n += 1)),
                    )
                    .push(
                        button("Reset")
                            .style(ButtonStyle::Destructive)
                            .on_click(move || {
                                count.set(0);
                                volume.set(0.65);
                                notifications.set(true);
                                compact_mode.set(false);
                            }),
                    ),
            )
            .push(
                switch("Notifications", notifications.get()).on_click(move || {
                    notifications.update(|v| *v = !*v);
                }),
            )
            .push(
                checkbox("Compact spacing", compact_mode.get()).on_click(move || {
                    compact_mode.update(|v| *v = !*v);
                }),
            )
            .push(Text::new(format!("Audio Level: {pct}%")).font_size(14.0))
            .push(progress_bar(volume.get()))
            .push(slider(volume.get(), 0.0, 1.0).on_slider_change(move |v| {
                volume.set(v);
            }))
            .push(
                HStack::new(10.0)
                    .push(
                        button("Vol -10%")
                            .style(ButtonStyle::Ghost)
                            .on_click(move || {
                                volume.update(|v| *v = (*v - 0.1).clamp(0.0, 1.0));
                            }),
                    )
                    .push(
                        button("Vol +10%")
                            .style(ButtonStyle::Secondary)
                            .on_click(move || {
                                volume.update(|v| *v = (*v + 0.1).clamp(0.0, 1.0));
                            }),
                    ),
            )
            .pad(28.0)
    });
}
