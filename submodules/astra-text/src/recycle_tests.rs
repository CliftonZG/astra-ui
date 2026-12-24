use crate::{AtlasRegion, FontStyle, GlyphAtlas, GlyphKey, TextEngine, VectorIcon};

// Leave a short strip on the final shelf, as happens after many zoom levels.
fn fill_last_shelf(engine: &mut TextEngine, remaining: u32) {
    let atlas = engine.atlas_mut();
    let width = atlas.width() - 3 - remaining;
    let height = atlas.height() - 3;
    let key = GlyphKey {
        font_slot: 254,
        glyph_id: 0,
        size_tenths: 1,
    };
    atlas
        .insert(
            key,
            width,
            height,
            0,
            0,
            &vec![0; (width * height) as usize],
        )
        .unwrap();
}

fn mask(atlas: &GlyphAtlas, region: AtlasRegion) -> Vec<u8> {
    let x = (region.u0 * atlas.width() as f32).round() as usize;
    let y = (region.v0 * atlas.height() as f32).round() as usize;
    let mut pixels = Vec::new();
    for row in y..y + region.height as usize {
        let start = row * atlas.width() as usize + x;
        pixels.extend_from_slice(&atlas.pixels()[start..start + region.width as usize]);
    }
    pixels
}

#[test]
fn mid_line_recycle_preserves_every_glyph_on_first_draw_and_cache_hit() {
    let mut clean = TextEngine::new();
    if !clean.has_fonts() {
        return;
    }
    let label = "0 Errors, 0 Warnings   Line 12, Column 3   LF   UTF-8   4 spaces";
    let expected = clean.shape_line(label, FontStyle::Mono, 11., 2.);
    assert!(!expected.glyphs.is_empty());
    let mut engine = TextEngine::new();
    fill_last_shelf(&mut engine, 120);
    for draw in 1..=2 {
        let actual = engine.shape_line_cached(label, FontStyle::Mono, 11., 2.);
        assert_eq!(engine.shape_cache_hits(), draw - 1);
        assert_eq!(engine.atlas_epoch(), 1);
        assert_eq!(actual.glyphs.len(), expected.glyphs.len());
        for (index, (a, b)) in actual.glyphs.iter().zip(&expected.glyphs).enumerate() {
            assert!(
                mask(engine.atlas(), a.region) == mask(clean.atlas(), b.region),
                "draw {draw}, glyph {index} points at stale atlas pixels"
            );
        }
    }
}

#[test]
fn oversized_run_preserves_width_without_caching_invalid_regions() {
    let mut engine = TextEngine::new();
    if !engine.has_fonts() {
        return;
    }
    engine.atlas = GlyphAtlas::new(64, 64);
    for _ in 0..2 {
        let line = engine.shape_line_cached("ABCDEFGHIJKLMNOPQRSTUVWXYZ", FontStyle::Mono, 24., 1.);
        assert!(line.width > 0.);
        assert!(line.glyphs.is_empty());
    }
    assert_eq!(engine.shape_cache_hits(), 0);
    assert!(!engine
        .shape_line("OK", FontStyle::Mono, 12., 1.)
        .glyphs
        .is_empty());
}

#[test]
fn icon_recycles_full_atlas_instead_of_disappearing() {
    let mut engine = TextEngine::new();
    fill_last_shelf(&mut engine, 0);
    let icon = VectorIcon::from_name("git_branch").unwrap();
    let region = engine.rasterize_icon(icon, 13., 2.);
    assert_eq!(region.width, 26);
    assert!(mask(engine.atlas(), region).iter().any(|&pixel| pixel > 0));
    assert_eq!(engine.atlas_epoch(), 1);
}
