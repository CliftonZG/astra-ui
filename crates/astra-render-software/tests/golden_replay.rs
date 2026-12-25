//! Golden-pixel replay: an `astra-ice` recording asserting rasterized frames via `RgbaCanvas`.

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

fn current_pixel_hash() -> (u64, (f32, f32)) {
    let mut scene = TestScene::new(Constraints {
        max_width: SIZE.0,
        max_height: SIZE.1,
    });
    let snap = scene.render(app());
    let r = snap.hit_targets[0].rect;
    (
        rasterize(&snap.display_list).expect("hash"),
        (r.x + r.width / 2.0, r.y + r.height / 2.0),
    )
}

#[test]
fn recording_asserts_golden_pixels_through_the_cpu_rasterizer() {
    let (golden, (cx, cy)) = current_pixel_hash();

    let mut rec = Recording::new(SIZE.0, SIZE.1);
    rec.expect(Expect::Pixels(golden))
        .step(Step::Click(cx, cy))
        .expect(Expect::Action("save".into()))
        .expect(Expect::Pixels(golden));

    // Survives a text round trip, so goldens can live in checked-in `.ice` files.
    let replayed = Recording::parse(&rec.to_text()).expect("parse");
    let report = replayed.play_with(app, rasterize);
    assert!(report.passed(), "{:?}", report.failures);
    assert_eq!(report.expectations_checked, 3);
}

#[test]
fn pixel_expectations_fail_on_drift_or_without_a_renderer() {
    let (golden, _) = current_pixel_hash();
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
