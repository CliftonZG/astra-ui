//! Golden-pixel replay: an `astra-ice` recording asserting rasterized frames via `RgbaCanvas`.

use astra::events::KeyMods;
use astra::prelude::*;
use astra::recording::{Expect, Recording, Step};
use astra::testing::TestScene;
use astra_render::DisplayList;
use astra_render_software::RgbaCanvas;

const SIZE: (f32, f32) = (240.0, 80.0);

fn app() -> impl View {
    button("Save").on_click_id("save")
}

fn rasterize(list: &DisplayList) -> Option<u64> {
    let mut canvas = RgbaCanvas::new(SIZE.0 as u32, SIZE.1 as u32, [14, 17, 23, 255]);
    canvas.render(list, 1.0);
    Some(canvas.pixel_hash())
}

fn tab_key() -> UiEvent {
    UiEvent::KeyDown {
        key: "Tab".into(),
        mods: KeyMods::default(),
    }
}

fn current_pixel_hashes() -> (u64, u64, (f32, f32)) {
    let mut scene = TestScene::new(Constraints {
        max_width: SIZE.0,
        max_height: SIZE.1,
    });
    let snap = scene.render(app());
    let r = snap.hit_targets[0].rect;
    let center = (r.x + r.width / 2.0, r.y + r.height / 2.0);
    let unfocused = rasterize(&snap.display_list).expect("unfocused hash");
    // Keyboard focus sets `focus_visible = true`, painting a visible 2px focus ring.
    // Pointer clicks intentionally clear `focus_visible` (see tab_and_dock_ergonomics.rs).
    scene.dispatch(tab_key());
    let focused_snap = scene.render(app());
    let focused = rasterize(&focused_snap.display_list).expect("focused hash");
    (unfocused, focused, center)
}

#[test]
fn recording_asserts_golden_pixels_through_the_cpu_rasterizer() {
    let (unfocused, focused, (cx, cy)) = current_pixel_hashes();
    assert_ne!(
        unfocused, focused,
        "keyboard-focusing the button should paint a visible focus ring"
    );

    let mut rec = Recording::new(SIZE.0, SIZE.1);
    rec.expect(Expect::Pixels(unfocused))
        .step(Step::Key {
            key: "Tab".into(),
            mods: KeyMods::default(),
        })
        .expect(Expect::Pixels(focused))
        .step(Step::Click(cx, cy))
        .expect(Expect::Action("save".into()))
        .expect(Expect::Pixels(unfocused));

    // Survives a text round trip, so goldens can live in checked-in `.ice` files.
    let replayed = Recording::parse(&rec.to_text()).expect("parse");
    let report = replayed.play_with(app, rasterize);
    assert!(report.passed(), "{:?}", report.failures);
    assert_eq!(report.expectations_checked, 4);
}

#[test]
fn pixel_expectations_fail_on_drift_or_without_a_renderer() {
    let (golden, _, _) = current_pixel_hashes();
    let mut rec = Recording::new(SIZE.0, SIZE.1);
    rec.expect(Expect::Pixels(golden ^ 1));

    let drift = rec.play_with(app, rasterize);
    assert!(
        drift.failures[0].contains("pixel mismatch"),
        "{:?}",
        drift.failures
    );
    assert!(rec.play(app).failures[0].contains("needs a renderer"));
}
