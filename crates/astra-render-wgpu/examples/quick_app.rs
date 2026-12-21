//! Minimal live GPU app built with `Copy` signals, `ViewExt`, and `run_app`.
//!
//! Run with:
//! `cargo run -p astra-render-wgpu --example quick_app`

use astra_reactive::{memo, signal};
use astra_render_wgpu::app_runner::{run_app, AppConfig};
use astra_widgets::{Button, ButtonStyle, HStack, Text, VStack, ViewExt};

fn main() {
    // Zero `&runtime`, zero `scope`, zero `.clone()` — `count` and `doubled` are `Copy`!
    let count = signal(0_i32);
    let doubled = memo(move || count.get() * 2);

    let cfg = AppConfig::default().title("Astra UI — 20-Line App").size(480.0, 260.0);
    run_app(cfg, move |actions| {
        actions.on("inc", move || count.update(|n| *n += 1));
        actions.on("dec", move || count.update(|n| *n -= 1));
        actions.on("reset", move || count.set(0));

        VStack::new(16.0)
            .push(Text::new("Zero-Boilerplate Astra UI").font_size(22.0).bold())
            .push(Text::new(format!("Count: {}  (doubled: {})", count.get(), doubled.get())).font_size(16.0))
            .push(
                HStack::new(10.0)
                    .push(Button::new(" - ").on_click_id("dec"))
                    .push(Button::new(" + Increment ").style(ButtonStyle::Primary).on_click_id("inc"))
                    .push(Button::new("Reset").on_click_id("reset")),
            )
            .pad(28.0)
    });
}
