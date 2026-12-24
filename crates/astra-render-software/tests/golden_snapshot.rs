//! End-to-end tie-in: P3's `TestScene` snapshot -> P4's software capture, no GPU required.
//!
//! Proves the `SceneSnapshot.display_list` produced by the headless harness feeds straight into
//! [`astra_render_software::capture`], and that the result is byte-stable so its `pixel_hash` is a
//! usable software golden. `capture` lives in `astra-render-software` (not on `TestScene`) because
//! `astra` must not depend on this crate; this test exercises the documented call shape.

use astra::prelude::*;
use astra::testing::TestScene;
use astra_render_software::{assert_golden, capture, capture_snapshot_like};

const BG: [u8; 4] = [14, 17, 23, 255];

fn small_view() -> impl View {
    // A button paints a filled rounded-rect background, so the software rasterizer (which
    // ignores text) still produces non-background pixels to diff against.
    col![button("Save").on_click_id("save").size(120.0, 24.0)]
}

#[test]
fn testscene_snapshot_captures_to_a_stable_software_golden() {
    let mut scene = TestScene::new(Constraints {
        max_width: 160.0,
        max_height: 48.0,
    });
    let snap = scene.render(small_view());

    let a = capture(&snap.display_list, 160, 48, 1.0, BG);
    let b = capture_snapshot_like(&snap.display_list, (160, 48), 1.0, BG);

    // Identical snapshot input is byte-stable across capture calls.
    assert_eq!(a.pixel_hash(), b.pixel_hash());
    assert!(
        assert_golden(&a, &b, 0).is_ok(),
        "{}",
        a.diff(&b, 0).summary()
    );

    // The frame actually drew something (the capture is not just the background).
    let bg_canvas = capture(&astra_render::DisplayList::new(), 160, 48, 1.0, BG);
    assert!(
        !a.diff(&bg_canvas, 0).is_match(),
        "scene snapshot should differ from an empty canvas"
    );
}
