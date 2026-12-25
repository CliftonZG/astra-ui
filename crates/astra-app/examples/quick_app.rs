//! Minimal live GPU app built with `Copy` signals, typed `on_click` closures, and `astra-app`.
//!
//! Run with:
//! `cargo run -p astra-app --example quick_app`

use astra::prelude::*;
use astra_app::{run_app, AppConfig};

fn main() {
    // Zero `&runtime`, zero `scope`, zero `.clone()`, zero magic action strings.
    let count = signal(0_i32);
    let doubled = memo(move || count.get() * 2);

    let cfg = AppConfig::default()
        .title("Astra UI — 20-Line App")
        .size(480.0, 260.0);

    run_app(cfg, move || {
        VStack::new(16.0)
            .push(
                Text::new("Zero-Boilerplate Astra UI")
                    .font_size(22.0)
                    .bold(),
            )
            .push(
                Text::new(format!(
                    "Count: {}  (doubled: {})",
                    count.get(),
                    doubled.get()
                ))
                .font_size(16.0),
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
                    .push(button("Reset").on_click(move || count.set(0))),
            )
            .pad(28.0)
    });
}
