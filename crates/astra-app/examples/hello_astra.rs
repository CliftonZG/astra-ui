//! Zero-boilerplate showcase running through the real `astra::AstraApp` pipeline via `astra-app`.
//!
//! Demonstrates:
//! - `Copy` reactive signals & memos (`signal`, `memo`)
//! - Direct typed closure callbacks (`on_click(|| ...)`) — zero magic action strings
//! - Real `AstraApp` Flexbox layout, text shaping, and widget painting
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

        VStack::new(spacing)
            .push(Text::new("Hello Astra App").font_size(26.0).bold())
            .push(
                Text::new(format!(
                    "Count: {}  (doubled: {})",
                    count.get(),
                    doubled.get()
                ))
                .font_size(15.0),
            )
            .push(
                HStack::new(10.0)
                    .push(button(" - ").style(ButtonStyle::Secondary).on_click(move || {
                        count.update(|n| *n -= 1);
                    }))
                    .push(button(" + Increment ").style(ButtonStyle::Primary).on_click(move || {
                        count.update(|n| *n += 1);
                    }))
                    .push(button("Reset").style(ButtonStyle::Destructive).on_click(move || {
                        count.set(0);
                        progress.set(0.45);
                        notifications.set(true);
                        compact.set(false);
                    })),
            )
            .push(switch("Notifications", notifications.get()).on_click(move || {
                notifications.update(|v| *v = !*v);
            }))
            .push(checkbox("Compact spacing", compact.get()).on_click(move || {
                compact.update(|v| *v = !*v);
            }))
            .push(Text::new(format!("Progress: {pct}%")).font_size(14.0))
            .push(progress_bar(progress.get()))
            .push(slider(progress.get(), 0.0, 1.0).on_slider_change(move |v| {
                progress.set(v);
            }))
            .push(
                HStack::new(10.0)
                    .push(button("-10%").style(ButtonStyle::Ghost).on_click(move || {
                        progress.update(|p| *p = (*p - 0.1).clamp(0.0, 1.0));
                    }))
                    .push(button("+10%").style(ButtonStyle::Secondary).on_click(move || {
                        progress.update(|p| *p = (*p + 0.1).clamp(0.0, 1.0));
                    })),
            )
            .pad(28.0)
    });
}
