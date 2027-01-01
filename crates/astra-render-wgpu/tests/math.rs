use astra::prelude::*;
use astra::testing::TestScene;
use astra_render_wgpu::tessellate_display_list;
use astra_text::{FontStyle, TextEngine};

#[test]
fn formula_uses_glyph_atlas_and_retains_shape_at_high_dpi() {
    let mut scene = TestScene::new(Constraints {
        max_width: 360.0,
        max_height: 180.0,
    });
    let frame = scene.render(math(r"\frac{x}{y}").font_size(28.0));
    let mut engine = TextEngine::empty();
    for dpi in [1.0, 2.0] {
        let batches = tessellate_display_list(
            &frame.display_list,
            360.0 * dpi,
            180.0 * dpi,
            dpi,
            &mut engine,
            FontStyle::Sans,
        );
        let glyphs: Vec<_> = batches
            .iter()
            .flat_map(|b| &b.vertices)
            .filter(|v| v.params[2] == 3.0)
            .collect();
        assert_eq!(glyphs.len(), 12, "two positioned glyph quads");
        assert!(
            glyphs[0].pos[1] > glyphs[6].pos[1],
            "numerator above denominator in NDC"
        );
    }
    assert_eq!(engine.atlas().glyph_count(), 4);
}
