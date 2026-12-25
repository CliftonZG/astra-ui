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
