#![cfg(feature = "text")]

use astra::prelude::*;
use astra::testing::TestScene;
use astra_render_software::RgbaCanvas;
use astra_text::{FontStyle, TextEngine};

#[test]
fn fraction_renders_above_and_below_the_rule_without_system_fonts() {
    let mut scene = TestScene::new(Constraints {
        max_width: 200.0,
        max_height: 140.0,
    });
    let formula = math(r"\frac{a}{b}").font_size(32.0);
    let frame = scene.render(col![0.0; formula.foreground([0.2, 0.8, 0.4, 1.0])].pad(4.0));
    let mut engine = TextEngine::empty();
    for scale in [1.0, 2.0] {
        let mut pixels = RgbaCanvas::new(400, 280, [0; 4]);
        pixels.render_with_text(&frame.display_list, scale, &mut engine, FontStyle::Sans);
        let rows: Vec<_> = pixels
            .pixels
            .as_chunks::<1600>()
            .0
            .iter()
            .map(|row| {
                row.as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[1] > p[0] && p[3] > 60)
                    .count()
            })
            .collect();
        let bar = rows.iter().enumerate().max_by_key(|(_, n)| *n).unwrap().0;
        assert!(rows[bar] as f32 > 10.0 * scale);
        assert!(rows[..bar.saturating_sub(3)].iter().sum::<usize>() > 12);
        assert!(rows[bar + 3..].iter().sum::<usize>() > 12);
        assert!(!engine.has_fonts());
    }
    assert!(engine.atlas().glyph_count() >= 4);
}
