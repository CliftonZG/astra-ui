use super::*;
use astra_text::{FontStyle, TextEngine};

#[test]
fn coretext_rasterizer_produces_crisp_sfns_glyphs_and_empty_space() {
    let mut engine = TextEngine::empty();
    if !engine.register_font_file(
        FontStyle::Sans,
        "/System/Library/Fonts/SFNS.ttf",
        Some(400.0),
    ) {
        return;
    }
    engine.set_glyph_rasterizer(Some(Arc::new(CoreTextRasterizer::new())));
    let light = engine.shape_line_cached_polarity("board ", FontStyle::Sans, 11.0, 2.0, false);
    let dark = engine.shape_line_cached_polarity("board ", FontStyle::Sans, 11.0, 2.0, true);
    assert_eq!(light.glyphs.len(), 5);
    assert_eq!(dark.glyphs.len(), 5);
    assert_ne!(light.glyphs[0].region.u0, dark.glyphs[0].region.u0);
    assert!(engine.atlas().glyph_count() >= 10);
}
