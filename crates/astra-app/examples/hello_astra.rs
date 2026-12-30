//! Zero-boilerplate showcase running through the real `astra::AstraApp` pipeline via `astra-app`.
//!
//! Demonstrates `col!`, `row!`, `txt!`, `Copy` signals/memos, `on_click`, and two-way
//! `switch_bind` / `checkbox_bind` / `slider_bind` helpers.
//!
//! Run with:
//! `cargo run -p astra-app --example hello_astra`

use astra::prelude::*;
use astra_app::{run_app, AppConfig};

fn main() {
    let count = signal(0_i32);
    let doubled = memo(move || count.get() * 2);
    let notifications = signal(true);
    let compact = signal(false);
    let progress = signal(0.45_f32);

    let cfg = AppConfig::default()
        .title("Astra App — Real AstraApp Pipeline")
        .size(620.0, 420.0);

    run_app(cfg, move || {
        let spacing = if compact.get() { 8.0 } else { 14.0 };
        let pct = (progress.get() * 100.0).round() as i32;

        col![spacing;
            txt!("Hello Astra App").font_size(26.0).bold(),
            txt!("Count: {}  (doubled: {})", count.get(), doubled.get()).font_size(15.0),
            row![10.0;
                button(" - ").style(ButtonStyle::Secondary).on_click(move || count.update(|n| *n -= 1)),
                button(" + Increment ").style(ButtonStyle::Primary).on_click(move || count.update(|n| *n += 1)),
                button("Reset").style(ButtonStyle::Destructive).on_click(move || {
                    count.set(0);
                    progress.set(0.45);
                    notifications.set(true);
                    compact.set(false);
                }),
            ],
            switch_bind("Notifications", notifications),
            checkbox_bind("Compact spacing", compact),
            txt!("Progress: {pct}%").font_size(14.0),
            progress_bar(progress.get()),
            slider_bind(progress, 0.0, 1.0).a11y_label("Progress"),
            row![10.0;
                button("-10%").style(ButtonStyle::Ghost).on_click(move || progress.update(|p| *p = (*p - 0.1).clamp(0.0, 1.0))),
                button("+10%").style(ButtonStyle::Secondary).on_click(move || progress.update(|p| *p = (*p + 0.1).clamp(0.0, 1.0))),
            ],
        ]
        .pad(28.0)
    });
}
