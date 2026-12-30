//! Minimal live GPU app built with `Copy` signals, typed `on_click` closures, and `astra-app`.
//!
//! Run with:
//! `cargo run -p astra-app --example quick_app`

use astra::prelude::*;
use astra_app::{run_app, AppConfig};

fn main() {
    let count = signal(0_i32);
    let doubled = memo(move || count.get() * 2);

    let cfg = AppConfig::default()
        .title("Astra UI — Counter")
        .size(480.0, 260.0);

    run_app(cfg, move || {
        col![16.0;
            text("Astra UI Counter").font_size(22.0).bold(),
            txt!("Count: {}  (doubled: {})", count.get(), doubled.get()).font_size(16.0),
            row![10.0;
                button(" - ").on_click(move || count.update(|n| *n -= 1)),
                button(" + Increment ")
                    .style(ButtonStyle::Primary)
                    .on_click(move || count.update(|n| *n += 1)),
                button("Reset").on_click(move || count.set(0)),
            ],
        ]
        .pad(28.0)
    });
}
