//! Public interactive showcase demonstrating Astra UI's core building blocks in one runnable app:
//! - Copyable reactive signals & memos (`signal`, `memo`) with zero `.clone()`
//! - Typed closure callbacks (`on_click`) + `ButtonStyle` presets
//! - Live `Switch`, `Checkbox`, `Slider`, `ProgressBar`, and `Text` controls
//!
//! Run with:
//! `cargo run -p astra-render-wgpu --example interactive_showcase`

use astra_reactive::{memo, signal};
use astra_render_wgpu::app_runner::{run_app, AppConfig};
use astra_widgets::{
    Button, ButtonStyle, Checkbox, HStack, ProgressBar, Slider, Switch, Text, VStack, ViewExt,
};

fn main() {
    let count = signal(0_i32);
    let doubled = memo(move || count.get() * 2);
    let notifications = signal(true);
    let compact_mode = signal(false);
    let volume = signal(0.65_f32);

    let cfg = AppConfig::default()
        .title("Astra UI — Interactive Showcase")
        .size(620.0, 440.0);

    run_app(cfg, move |actions| {
        actions.on("inc", move || count.update(|n| *n += 1));
        actions.on("dec", move || count.update(|n| *n -= 1));
        actions.on("reset", move || {
            count.set(0);
            volume.set(0.65);
            notifications.set(true);
            compact_mode.set(false);
        });
        actions.on("toggle_notif", move || notifications.update(|v| *v = !*v));
        actions.on("toggle_compact", move || compact_mode.update(|v| *v = !*v));
        actions.on_slider("volume", move |v| volume.set(v));
        actions.on("vol_down", move || volume.update(|v| *v = (*v - 0.1).clamp(0.0, 1.0)));
        actions.on("vol_up", move || volume.update(|v| *v = (*v + 0.1).clamp(0.0, 1.0)));

        let spacing = if compact_mode.get() { 8.0 } else { 14.0 };
        let pct = (volume.get() * 100.0).round() as i32;

        VStack::new(spacing)
            .push(Text::new("Astra UI Interactive Showcase").font_size(24.0).bold())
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
                    .push(Button::new(" - ").style(ButtonStyle::Secondary).on_click_id("dec"))
                    .push(Button::new(" + Increment ").style(ButtonStyle::Primary).on_click_id("inc"))
                    .push(Button::new("Reset").style(ButtonStyle::Destructive).on_click_id("reset")),
            )
            .push(Switch::new(notifications.get()).label("Notifications").on_click_id("toggle_notif"))
            .push(Checkbox::new("Compact spacing", compact_mode.get()).on_click_id("toggle_compact"))
            .push(Text::new(format!("Audio Level: {pct}%")).font_size(14.0))
            .push(ProgressBar::new(volume.get()))
            .push(Slider::new(volume.get(), 0.0, 1.0).on_click_id("volume"))
            .push(
                HStack::new(10.0)
                    .push(Button::new("Vol -10%").style(ButtonStyle::Ghost).on_click_id("vol_down"))
                    .push(Button::new("Vol +10%").style(ButtonStyle::Secondary).on_click_id("vol_up")),
            )
            .pad(28.0)
    });
}
