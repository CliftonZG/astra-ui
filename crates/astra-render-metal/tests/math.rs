use astra::prelude::*;
use astra::render::EffectQuality;
use astra::testing::TestScene;
use astra_render_metal::{
    build_scissored_text_batches, build_unified_frame_plan, OrderedDrawBatch, UnifiedFrameConfig,
};
use astra_text::{FontStyle, TextEngine};

#[test]
fn unified_and_text_only_metal_plans_keep_math_glyph_origins() {
    let mut scene = TestScene::new(Constraints {
        max_width: 360.0,
        max_height: 180.0,
    });
    let frame = scene.render(math(r"x^2").font_size(24.0));
    let mut engine = TextEngine::empty();
    let cfg = UnifiedFrameConfig {
        viewport: (360.0, 180.0),
        scale_factor: 2.0,
        drawable_size: (720, 360),
        default_style: FontStyle::Sans,
        effect_quality: EffectQuality::Balanced,
    };
    let plan = build_unified_frame_plan(&frame.display_list, &mut engine, &cfg);
    let glyphs = plan
        .batches
        .iter()
        .find_map(|batch| match batch {
            OrderedDrawBatch::Text { vertices, .. } => Some(vertices),
            _ => None,
        })
        .unwrap();
    assert_eq!(glyphs.len(), 2);
    assert!(glyphs[0].rect_ndc[0] < glyphs[1].rect_ndc[0]);
    assert!(glyphs[0].rect_ndc[1] < glyphs[1].rect_ndc[1]);
    let text = build_scissored_text_batches(
        &frame.display_list,
        &mut engine,
        cfg.default_style,
        cfg.viewport,
        cfg.scale_factor,
        cfg.drawable_size,
    );
    assert_eq!(text[0].vertices.len(), 2);
    assert_eq!(text[0].vertices[1].rect_ndc, glyphs[1].rect_ndc);
    assert_eq!(engine.atlas().glyph_count(), 2);
}
