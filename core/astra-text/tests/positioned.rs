use astra_text::{FontStyle, TextEngine, FALLBACK_SANS};
use std::sync::Arc;

fn letter_a() -> u16 {
    rustybuzz::Face::from_slice(FALLBACK_SANS, 0)
        .unwrap()
        .glyph_index('A')
        .unwrap()
        .0
}

#[test]
fn supplied_glyphs_do_not_pollute_the_primary_or_fallback_font_chain() {
    let mut engine = TextEngine::empty();
    let font: Arc<[u8]> = Arc::from(FALLBACK_SANS);
    let glyph = letter_a();
    let positions = [(glyph, 21.0, (3.0, 20.0)), (glyph, 21.0, (30.0, 40.0))];
    let first = engine.rasterize_glyph_run(&font, positions.into_iter(), 1.0, false);
    assert_eq!(first.len(), 2);
    assert_eq!(first[0].region, first[1].region);
    assert_eq!(first[1].x - first[0].x, 27.0);
    assert_eq!(first[1].y - first[0].y, 20.0);
    let same_bytes = Arc::from(FALLBACK_SANS);
    let replayed = engine.rasterize_glyph_run(&same_bytes, positions.into_iter(), 1.0, false);
    assert_eq!(replayed, first);
    assert_eq!(engine.atlas().glyph_count(), 1);
    assert!(!engine.has_fonts());
    assert_eq!(engine.fallback_count(), 0);
    assert!(engine.register_font_bytes(FontStyle::Sans, FALLBACK_SANS.to_vec()));
    let normal = engine.shape_line("A", FontStyle::Sans, 21.0, 1.0);
    assert_eq!(normal.glyphs.len(), 1);
    let supplied = engine.rasterize_glyph_run(&font, positions.into_iter(), 1.0, false);
    assert_ne!(normal.glyphs[0].region, supplied[0].region);
    assert_eq!(engine.atlas().glyph_count(), 2);
}

#[test]
fn rejects_invalid_font_bytes_and_nonfinite_placement_without_caching() {
    let mut engine = TextEngine::empty();
    let glyph = letter_a();
    let valid = [(glyph, 16.0, (2.0, 18.0))];
    assert!(engine
        .rasterize_glyph_run(&Arc::from([0, 1, 2]), valid.into_iter(), 1.0, true)
        .is_empty());
    let invalid = [
        (glyph, 0.0, (0.0, 0.0)),
        (glyph, f32::INFINITY, (0.0, 0.0)),
        (glyph, f32::MAX, (0.0, 0.0)),
        (glyph, 20.0, (f32::NAN, 0.0)),
    ];
    assert!(engine
        .rasterize_glyph_run(&Arc::from(FALLBACK_SANS), invalid.into_iter(), 2.0, false)
        .is_empty());
    assert_eq!(engine.atlas().glyph_count(), 0);
}
