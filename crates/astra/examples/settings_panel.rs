//! Minimal, readable tour of Astra UI's core mental model.
//!
//! Run with:
//! `cargo run -p astra --example settings_panel`

use astra::animation::{Animatable, AnimationClock, SpringSpec};
use astra::devtools::{FrameBudget, RefreshTarget};
use astra::prelude::*;
use astra::render::{BackdropMaterial, ColorRgba, EffectPolicy, EffectQuality};
use astra::widgets::{hsplit, DividerStyle};

#[component]
fn settings_view(quality_label: &str, blur_radius: f32) -> impl View {
    col![16.0;
        text("Appearance Settings").font_size(24.0).bold(),
        text(format!("Active effect tier: {quality_label}")),
        row![12.0;
            switch("Liquid Glass", true),
            checkbox("Auto-wrap long text", true),
        ],
        row![12.0;
            slider(blur_radius, 0.0, 32.0),
            progress_bar((blur_radius / 32.0).clamp(0.0, 1.0)),
        ],
        row![8.0;
            button("Reset"),
            button("Save").style(ButtonStyle::Primary),
        ],
    ]
    .padding(24.0)
}

fn main() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let bounds = Constraints {
        max_width: 960.0,
        max_height: 640.0,
    };

    // 1. Fine-grained reactive state with equality cutoff (Memo::new_eq).
    let quality = Signal::new(&app.runtime, EffectQuality::Ultra);
    let label = Memo::new_eq(&app.runtime, app.root_scope, {
        let quality = quality.clone();
        move || quality.get().label().to_string()
    });

    // 2. Mount the declarative view tree.
    let first = app.mount_and_render(settings_view(&label.get(), 18.0), bounds);
    let second = app.render_frame(1, bounds);

    // 3. Smooth spring animation with idle-aware clock (0 CPU wakeups once settled).
    let clock = AnimationClock::new();
    let mut blur = Animatable::new(0.0_f32);
    blur.animate_to(18.0, SpringSpec::SMOOTH);
    let mut frames = 0;
    while blur.is_running() && frames < 120 {
        blur.tick(1.0 / 60.0);
        frames += 1;
    }

    // 4. One material intent resolves cleanly across every quality tier.
    let glass = BackdropMaterial::LiquidGlass {
        tint: ColorRgba {
            r: 0.1,
            g: 0.12,
            b: 0.16,
            a: 0.5,
        },
        blur_radius: 18.0,
        refraction: 14.0,
        dispersion: 1.4,
        rim_light: 0.7,
        thickness: 22.0,
        saturation: 1.25,
    };
    let resolved_battery =
        glass.resolve_for(EffectQuality::Lightweight, EffectPolicy::FollowGlobal);

    // 5. Resizable split pane: a file tree beside the settings editor. Children are passed to
    //    `hsplit` by value; configuration (ratio, min extents, divider) is chained after.
    let split = hsplit(
        col![8.0; text("Files").bold(), text("appearance.toml")],
        settings_view(&label.get(), 18.0),
    )
    .ratio(0.3)
    .min_extents(160.0, 320.0)
    .divider(DividerStyle {
        thickness: 1.0,
        handle: 8.0,
    })
    .on_resize_id("settings.split")
    .fill_max_size();
    let split_frame = app.mount_and_render(split, bounds);

    // 6. DevTools frame budget summary.
    let mut budget = FrameBudget::new(RefreshTarget::Hz120, 60);
    budget.record_frame(1, 3.2, false, 1);
    budget.record_frame(2, 0.4, true, 0);

    println!(
        "Frame 1 repainted: {} | Frame 2 repainted: {} (reused: {})",
        first.nodes_repainted, second.nodes_repainted, second.nodes_reused
    );
    println!(
        "Split pane painted {} nodes across both panes and the divider",
        split_frame.nodes_repainted
    );
    println!(
        "Spring settled at {:.2}px in {} ticks | clock active: {}",
        blur.get(),
        frames,
        clock.has_active()
    );
    println!("Battery-saver material: {resolved_battery:?}");
    println!(
        "Budget p50: {:.2}ms | partial ratio: {:.0}% | dropped: {}",
        budget.p50_ms().unwrap_or(0.0),
        budget.partial_ratio() * 100.0,
        budget.dropped_frames()
    );
}
