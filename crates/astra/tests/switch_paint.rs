//! The off-state switch track must be visible on a surface-colored background.
//!
//! Regression: a switch placed inside a surface-colored card painted its off track with
//! `theme.surface`, matching the card and vanishing (seen in the Hermes settings pane in light
//! mode). The off track now blends the foreground into the surface so it reads as a filled pill.

use astra::prelude::*;
use astra::render::{ColorRgba, DrawCommand};
use astra::testing::TestScene;

/// The fill color of the 42x22 switch track in a rendered frame, if present.
fn switch_track_fill(scene: &mut TestScene, on: bool) -> Option<ColorRgba> {
    let frame = scene.render(
        switch("Dark theme", on)
            .a11y_label("Dark theme")
            .size(220., 28.),
    );
    frame
        .display_list
        .commands
        .iter()
        .find_map(|cmd| match cmd {
            DrawCommand::RoundedRect { rect, color, .. }
                if (rect.width - 42.0).abs() < 0.5 && (rect.height - 22.0).abs() < 0.5 =>
            {
                Some(*color)
            }
            _ => None,
        })
}

fn approx_eq(a: ColorRgba, b: ColorRgba) -> bool {
    (a.r - b.r).abs() < 0.02 && (a.g - b.g).abs() < 0.02 && (a.b - b.b).abs() < 0.02
}

#[test]
fn off_switch_track_is_distinct_from_the_surface_in_light_mode() {
    let light = ThemeTokens::light();
    let surface = {
        let s = light.surface;
        ColorRgba {
            r: s.r,
            g: s.g,
            b: s.b,
            a: s.a,
        }
    };
    let mut scene = TestScene::new(Constraints {
        max_width: 240.,
        max_height: 40.,
    });
    scene.host.set_theme(light);

    let track = switch_track_fill(&mut scene, false).expect("switch should paint a track");
    assert!(
        !approx_eq(track, surface),
        "off track {track:?} must differ from surface {surface:?} to be visible on a card"
    );
}

#[test]
fn set_theme_after_mount_repaints_widget_colors_on_refresh() {
    // The run_app frame fix relies on this contract: a theme set between the view build and the
    // paint must reskin already-mounted widgets on the same pass. Mount under dark, switch to
    // light, refresh, and assert the switch label repainted in the light theme's foreground
    // (not the stale dark one — the "label stays gray until a full rebuild" bug).
    let mut scene = TestScene::new(Constraints {
        max_width: 240.,
        max_height: 40.,
    });
    scene.host.set_theme(ThemeTokens::dark());
    scene.render(
        switch("Dark theme", true)
            .a11y_label("Dark theme")
            .size(220., 28.),
    );

    scene.host.set_theme(ThemeTokens::light());
    let frame = scene
        .resize(Constraints {
            max_width: 240.,
            max_height: 40.,
        })
        .expect("refresh");

    let label = frame.display_list.commands.iter().find_map(|c| match c {
        DrawCommand::AlignedTextRun { text, color, .. } if text == "Dark theme" => Some(*color),
        _ => None,
    });
    let label = label.expect("label paints");
    let light_fg = ThemeTokens::light().foreground;
    assert!(
        approx_eq(label, ColorRgba { r: light_fg.r, g: light_fg.g, b: light_fg.b, a: light_fg.a }),
        "after set_theme(light)+refresh the label {label:?} should use the light foreground {light_fg:?}"
    );
}

#[test]
fn on_switch_track_uses_the_accent() {
    let light = ThemeTokens::light();
    let accent = ColorRgba {
        r: light.accent.r,
        g: light.accent.g,
        b: light.accent.b,
        a: light.accent.a,
    };
    let mut scene = TestScene::new(Constraints {
        max_width: 240.,
        max_height: 40.,
    });
    scene.host.set_theme(light);

    let track = switch_track_fill(&mut scene, true).expect("switch should paint a track");
    assert!(
        approx_eq(track, accent),
        "on track {track:?} should be the accent {accent:?}"
    );
}
