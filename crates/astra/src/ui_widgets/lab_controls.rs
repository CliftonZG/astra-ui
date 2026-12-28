//! Reusable interactive simulation transport bar and parameter deck chrome.
//!
//! Gives any simulation, algorithm visualizer, or interactive lab instant Play/Pause,
//! Step, Reset, speed presets, and tabular simulation-time readouts with `.preserve_focus(true)`.

use crate::prelude::*;
use astra_style_layout::ThemeTokens;

/// Renders a compact simulation transport strip emitting `{prefix}:toggle`, `{prefix}:step`,
/// `{prefix}:reset`, and `{prefix}:speed:{val}` actions without stealing focus.
#[must_use]
pub fn sim_transport_bar(
    theme: &ThemeTokens,
    prefix: &str,
    running: bool,
    speed: f64,
    sim_time_secs: f64,
) -> impl View {
    let play_label = if running { "Pause" } else { "Play" };
    let bar = hstack(6.0)
        .align_items(CrossAlign::Center)
        .push(
            button(play_label)
                .on_click_id(format!("{prefix}:toggle"))
                .preserve_focus(true),
        )
        .push(
            button("Step")
                .on_click_id(format!("{prefix}:step"))
                .preserve_focus(true),
        )
        .push(
            button("Reset")
                .on_click_id(format!("{prefix}:reset"))
                .preserve_focus(true),
        )
        .push(
            button("0.5×")
                .on_click_id(format!("{prefix}:speed:0.5"))
                .preserve_focus(true),
        )
        .push(
            button("1×")
                .on_click_id(format!("{prefix}:speed:1.0"))
                .preserve_focus(true),
        )
        .push(
            button("2×")
                .on_click_id(format!("{prefix}:speed:2.0"))
                .preserve_focus(true),
        )
        .push(text(format!("t = {sim_time_secs:.2}s  ({speed:.1}×)")).mono().muted());

    container(bar).pad(8.0)
        .rounded(theme.radius_md())
        .background(theme.surface)
        .border(1.0, theme.border())
}

/// Renders a themed parameter control card wrapping any interactive slider/toggle stack.
#[must_use]
pub fn param_deck<C: View + 'static>(theme: &ThemeTokens, title: impl Into<String>, content: C) -> impl View {
    let inner = vstack(8.0)
        .push(text(title).text_size(14.0).semibold())
        .push(divider())
        .push(content)
    ;
    container(inner).pad(12.0)
        .rounded(theme.radius_md())
        .background(theme.surface)
        .border(1.0, theme.border())
}
