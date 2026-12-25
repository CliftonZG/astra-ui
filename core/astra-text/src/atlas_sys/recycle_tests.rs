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

#[test]
fn lru_batch_eviction_keeps_hot_glyphs_and_reuses_cold_slots() {
    let mut atlas = GlyphAtlas::new(128, 128);
    let mk = |id: u16| GlyphKey {
        font_slot: 0,
        glyph_id: id,
        size_tenths: 140,
    };
    // Pack 4 glyphs of equal size (each < 25% of atlas area).
    for id in 0..4 {
        assert!(atlas.insert(mk(id), 20, 20, 0, 20, &[id as u8 + 1; 400]).is_some());
    }
    // Touch glyphs 0 and 1 so glyphs 2 and 3 become the least-recently-used.
    assert!(atlas.touch_and_get(&mk(0)).is_some());
    assert!(atlas.touch_and_get(&mk(1)).is_some());
    atlas.clear_dirty();

    let evicted = atlas.evict_lru_batch(0.5);
    assert_eq!(evicted, 2);
    assert!(atlas.get(&mk(0)).is_some(), "hot glyph 0 must stay cached");
    assert!(atlas.get(&mk(1)).is_some(), "hot glyph 1 must stay cached");
    assert!(atlas.get(&mk(2)).is_none(), "cold glyph 2 must be evicted");
    assert!(atlas.get(&mk(3)).is_none(), "cold glyph 3 must be evicted");
    assert_eq!(atlas.free_slot_count(), 2);

    // Inserting a new glyph reuses a reclaimed slot without clearing hot entries.
    let reused = atlas.insert(mk(99), 20, 20, 0, 20, &[77; 400]).expect("reuse slot");
    assert_eq!(reused.width, 20);
    assert_eq!(atlas.free_slot_count(), 1);
    assert!(atlas.get(&mk(0)).is_some());
    assert!(atlas.get(&mk(1)).is_some());
}
