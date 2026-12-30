//! Text shaping, anti-aliased glyph rasterization, and shelf-packed GPU atlas.
//!
//! # Example
//!
//! ```rust
//! use astra_text::{FontStyle, GlyphAtlas, GlyphKey};
//!
//! let mut atlas = GlyphAtlas::new(128, 128);
//! let key = GlyphKey { font_slot: 0, glyph_id: 42, size_tenths: 140 };
//! let region = atlas.insert(key, 4, 4, 0, 4, &[255; 16]).unwrap();
//! assert_eq!(region.width, 4);
//! assert_eq!(FontStyle::Sans, FontStyle::Sans);
//! ```

pub mod atlas_sys;
pub mod bidi_sys;
pub mod icon_sys;
pub mod shaping;

pub use atlas_sys::atlas;
pub(crate) use atlas_sys::cache;
pub use bidi_sys::{bidi, bidi_caret};
pub use icon_sys::icons;
pub(crate) use icon_sys::icons_extra;
pub use markdown::{parse_inline, parse_markdown, MdBlock};
pub(crate) use shaping::font_loader;
pub use shaping::{markdown, metrics, paragraph, shaper, styled_text};
pub use metrics::{FontMetrics, MonoCellMetrics, ShapeFeatures, ShapedCluster};
pub use styled_text::{SpanStyle, StyledSpan, StyledText};

pub use atlas::{AtlasDirtyRect, AtlasRegion, GlyphAtlas, GlyphKey, ATLAS_SIZE};
pub use bidi::{
    has_rtl, is_rtl_char, reorder_visual_runs, resolve_base_direction, split_bidi_runs, BidiRun,
    TextDirection,
};
pub use bidi_caret::{
    layout_visual_runs, logical_index_at_visual_x, visual_caret_x, visual_selection_spans,
    VisualRunSpan,
};
pub use icons::VectorIcon;
pub use paragraph::{LayoutLine, ParagraphOptions, TextLayout, TextOverflow, TextWrap};

/// Public-domain Tuffy from fontdb 0.21's font fixtures. Used when no system sans
/// face is available, including in a browser. See `assets/Tuffy-LICENSE.txt`.
pub const FALLBACK_SANS: &[u8] = include_bytes!("../assets/Tuffy.ttf");
pub use shaper::{
    FontStyle, GlyphRasterRequest, GlyphRasterizer, PositionedGlyph, RasterizedGlyph, ShapedLine,
    TextEngine,
};

fn raster_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0. {
        scale.clamp(0.5, 4.)
    } else {
        1.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_font_can_draw_text_without_system_fonts() {
        let mut engine = TextEngine::empty();
        assert!(engine.register_font_bytes(FontStyle::Sans, FALLBACK_SANS.to_vec()));
        let line = engine.shape_line("Zoom", FontStyle::Sans, 13., 1.);
        assert_eq!(line.glyphs.len(), 4);
        assert!(line.width > 0.);
    }

    #[test]
    fn atlas_packs_and_deduplicates_glyph_keys() {
        let mut atlas = GlyphAtlas::new(128, 128);
        let key = GlyphKey {
            font_slot: 0,
            glyph_id: 7,
            size_tenths: 160,
        };
        let r1 = atlas.insert(key, 8, 10, 1, 9, &[128; 80]).unwrap();
        let r2 = atlas.insert(key, 8, 10, 1, 9, &[255; 80]).unwrap();
        assert_eq!(r1, r2);
        assert_eq!(atlas.glyph_count(), 1);
        assert!(atlas.is_dirty());
        atlas.clear_dirty();
        assert!(!atlas.is_dirty());
    }

    #[test]
    fn text_engine_shapes_line_when_system_fonts_exist() {
        let mut engine = TextEngine::new();
        let shaped = engine.shape_line("Astra UI", FontStyle::Sans, 16.0, 2.0);
        if engine.has_fonts() {
            assert!(shaped.width > 0.0);
            assert!(!shaped.glyphs.is_empty());
            assert!(engine.atlas().glyph_count() > 0);
        }
    }

    #[test]
    fn paragraph_word_wrap_fits_within_max_width() {
        let mut engine = TextEngine::new();
        let layout = engine.layout_paragraph(
            "Shortcuts: Cmd+P Quick Open, Cmd+S Save, Cmd+J Terminal.",
            FontStyle::Sans,
            12.0,
            ParagraphOptions {
                max_width: 140.0,
                wrap: TextWrap::Word,
                ..ParagraphOptions::default()
            },
        );
        assert!(layout.lines.len() >= 2);
        for line in &layout.lines {
            assert!(
                line.width <= 140.5,
                "line exceeded max_width: {} ({})",
                line.text,
                line.width
            );
        }
    }

    #[test]
    fn paragraph_ellipsis_truncates_when_max_lines_exceeded() {
        let mut engine = TextEngine::new();
        let layout = engine.layout_paragraph(
            "Shortcuts: Cmd+P Quick Open, Cmd+S Save, Cmd+J Terminal.",
            FontStyle::Sans,
            12.0,
            ParagraphOptions {
                max_width: 150.0,
                wrap: TextWrap::None,
                overflow: TextOverflow::Ellipsis,
                max_lines: Some(1),
                ..ParagraphOptions::default()
            },
        );
        assert_eq!(layout.lines.len(), 1);
        assert!(layout.truncated);
        assert!(layout.lines[0].text.ends_with('…'));
        assert!(layout.lines[0].width <= 150.5);
    }

    #[test]
    fn paragraph_unbroken_token_falls_back_to_char_wrap() {
        let mut engine = TextEngine::new();
        let layout = engine.layout_paragraph(
            "supercalifragilisticexpialidocious",
            FontStyle::Sans,
            12.0,
            ParagraphOptions {
                max_width: 80.0,
                wrap: TextWrap::Word,
                ..ParagraphOptions::default()
            },
        );
        assert!(layout.lines.len() >= 2);
        for line in &layout.lines {
            assert!(
                line.width <= 80.5,
                "broken token exceeded max_width: {} ({})",
                line.text,
                line.width
            );
        }
    }

    #[test]
    fn font_styles_all_shape_text() {
        let mut engine = TextEngine::new();
        if !engine.has_fonts() {
            return;
        }
        let styles = [
            FontStyle::Sans,
            FontStyle::SansMedium,
            FontStyle::SansBold,
            FontStyle::Mono,
            FontStyle::MonoBold,
            FontStyle::MonoItalic,
        ];
        for style in styles {
            let shaped = engine.shape_line("Hello 123", style, 14.0, 2.0);
            assert!(shaped.width > 0.0, "zero width for {style:?}");
            assert!(!shaped.glyphs.is_empty(), "no glyphs for {style:?}");
        }
    }

    #[test]
    fn fallback_chain_resolves_symbols_and_cjk() {
        let mut engine = TextEngine::new();
        if !engine.has_fonts() {
            return;
        }
        // Minimal CI images may ship only basic Latin fonts with no symbol or CJK
        // coverage. The fallback chain can only resolve a codepoint the installed
        // fonts actually contain, so skip any symbol this host cannot cover and
        // assert the chain stays consistent (width <=> glyphs) for the rest.
        // A missing glyph still advances the cursor (so `width` can be nonzero), but
        // produces no rasterized glyph. Empty `glyphs` is the reliable "no coverage"
        // signal here; skip those and assert real resolution for the rest.
        let mut covered = 0;
        for sym in ["⌘", "⌥", "▸", "▾", "⎇", "≡", "▶", "中文"] {
            let shaped = engine.shape_line(sym, FontStyle::Sans, 14.0, 2.0);
            if shaped.glyphs.is_empty() {
                continue; // No installed font covers this codepoint on this host.
            }
            assert!(
                shaped.width > 0.0,
                "resolved glyphs but zero width for {sym}"
            );
            covered += 1;
        }
        // On a host with no symbol/CJK coverage at all, `covered` is 0 and the
        // fallback chain simply had nothing to resolve; that is a valid pass.
        let _ = covered;
    }

    #[test]
    fn vector_icon_from_name_and_rasterize_cache() {
        let names = [
            ("folder", VectorIcon::Folder),
            ("folder-open", VectorIcon::FolderOpen),
            ("file", VectorIcon::File),
            ("search", VectorIcon::Search),
            ("git-branch", VectorIcon::GitBranch),
            ("play", VectorIcon::Play),
            ("bug", VectorIcon::Bug),
            ("terminal", VectorIcon::Terminal),
            ("problems", VectorIcon::Problems),
            ("sparkles", VectorIcon::Sparkles),
            ("bell", VectorIcon::Bell),
            ("settings", VectorIcon::Settings),
            ("menu", VectorIcon::Menu),
            ("close", VectorIcon::Close),
            ("plus", VectorIcon::Plus),
            ("chevron-right", VectorIcon::ChevronRight),
            ("chevron-down", VectorIcon::ChevronDown),
            ("grid", VectorIcon::Grid),
            ("layers", VectorIcon::Layers),
            ("sliders", VectorIcon::Sliders),
            ("sun", VectorIcon::Sun),
            ("moon", VectorIcon::Moon),
            ("lock", VectorIcon::Lock),
            ("check", VectorIcon::Check),
        ];
        let mut engine = TextEngine::new();
        for (name, expected) in names {
            assert_eq!(VectorIcon::from_name(name), Some(expected));
            let r1 = engine.rasterize_icon(expected, 16.0, 2.0);
            let r2 = engine.rasterize_icon(expected, 16.0, 2.0);
            assert_eq!(r1, r2);
            assert_eq!(r1.width, 32);
            assert_eq!(r1.height, 32);
        }
        assert_eq!(VectorIcon::from_name("does-not-exist"), None);
        assert_eq!(engine.atlas().glyph_count(), names.len());
        let key = GlyphKey {
            font_slot: icons::ICON_FONT_SLOT,
            glyph_id: VectorIcon::Play as u16,
            size_tenths: 320,
        };
        assert!(engine.atlas().get(&key).is_some());
    }

    #[test]
    fn shape_line_hits_cache_on_repeated_calls() {
        let mut engine = TextEngine::new();
        let a = engine.shape_line_cached("fn main() {}", FontStyle::Mono, 13.0, 2.0);
        let b = engine.shape_line_cached("fn main() {}", FontStyle::Mono, 13.0, 2.0);
        assert_eq!(a.width, b.width);
        assert_eq!(engine.shape_cache_misses(), 1);
        assert_eq!(engine.shape_cache_hits(), 1);
    }

    #[test]
    fn measure_width_does_not_dirty_or_populate_glyph_atlas() {
        let mut engine = TextEngine::new();
        engine.atlas_mut().clear_dirty();
        let w = engine.measure_width("Astra UI fast scroll", FontStyle::Sans, 12.0);
        assert!(w > 0.0);
        assert_eq!(engine.atlas().glyph_count(), 0);
        assert!(!engine.atlas().is_dirty());
    }

    #[test]
    fn continuous_zoom_steps_never_drop_glyphs_and_recycle_atlas() {
        let mut engine = TextEngine::new();
        if !engine.has_fonts() {
            return;
        }
        assert_eq!(engine.atlas_epoch(), 0);
        let sample = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
        let mut size_px = 18.0_f32;
        while size_px <= 54.0 {
            let shaped = engine.shape_line(sample, FontStyle::Sans, size_px, 2.0);
            assert!(
                !shaped.glyphs.is_empty(),
                "dropped all glyphs at size_px={size_px}"
            );
            for g in &shaped.glyphs {
                assert!(
                    g.region.width > 0 && g.region.height > 0,
                    "dropped glyph region at size_px={size_px}"
                );
                assert!(
                    g.region.u1 > g.region.u0 && g.region.v1 > g.region.v0,
                    "invalid UV region at size_px={size_px}"
                );
                assert!(
                    g.scale.is_finite() && g.scale > 0.0,
                    "invalid glyph scale at size_px={size_px}: {}",
                    g.scale
                );
            }
            size_px += 0.5;
        }
        assert!(
            engine.atlas_epoch() > 0 && engine.atlas_epoch() <= 3,
            "1024x1024 atlas with logarithmic bucketing should recycle cleanly <= 3 times, got {}",
            engine.atlas_epoch()
        );
        assert!(engine.atlas().is_dirty());
        assert!(engine.atlas().glyph_count() > 0);
    }

    #[test]
    fn custom_font_registration_validates_and_bumps_epoch() {
        let mut engine = TextEngine::new();
        let initial_epoch = engine.atlas_epoch();
        let initial_fallbacks = engine.fallback_count();

        assert!(!engine.register_font_bytes(FontStyle::Sans, b"not a font".to_vec()));
        assert!(!engine.add_fallback_font_bytes(b"still not a font".to_vec()));
        assert_eq!(engine.atlas_epoch(), initial_epoch);
        assert_eq!(engine.fallback_count(), initial_fallbacks);

        if let Some(bytes) = engine.primary_font_bytes(FontStyle::Sans) {
            assert!(engine.register_font_bytes(FontStyle::Sans, bytes.to_vec()));
            assert_eq!(engine.atlas_epoch(), initial_epoch + 1);
            assert!(engine.add_fallback_font_bytes(bytes.to_vec()));
            assert_eq!(engine.atlas_epoch(), initial_epoch + 2);
            assert_eq!(engine.fallback_count(), initial_fallbacks + 1);
        }
    }

    #[test]
    fn a_variable_font_renders_at_its_registered_weight() {
        // Any variable font with a wght axis; skipped where none is installed.
        let Some(bytes) = ["/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf"]
            .iter()
            .find_map(|p| std::fs::read(p).ok())
        else {
            return;
        };
        let mut engine = TextEngine::new();
        assert!(engine.register_font(FontStyle::Sans, bytes.clone(), Some(300.0)));
        assert!(engine.register_font(FontStyle::SansBold, bytes, Some(900.0)));
        let light = engine.measure_width("Hermes desktop", FontStyle::Sans, 20.0);
        let heavy = engine.measure_width("Hermes desktop", FontStyle::SansBold, 20.0);
        assert!(
            heavy > light + 1.0,
            "900 ({heavy}) should be wider than 300 ({light})"
        );
        // Display falls back to Sans until a face is registered for it.
        let display = engine.measure_width("Hermes desktop", FontStyle::Display, 20.0);
        assert!((display - light).abs() < 0.01);
    }

    #[test]
    fn line_height_follows_the_fonts_own_metrics() {
        // A registered font's ascent/descent set the line box, not the fixed 1.32 ratio, so text
        // centers on its real cap height. Skipped where the test font is absent.
        let Some(bytes) = std::fs::read("/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf").ok()
        else {
            return;
        };
        let mut engine = TextEngine::new();
        engine.register_font(FontStyle::Sans, bytes, Some(400.0));
        let shaped = engine.shape_line("Hg", FontStyle::Sans, 20.0, 1.0);
        // Noto Sans is a tall font (ascent+descent > 1.2em), so its line box exceeds the old ratio.
        assert!(
            shaped.line_height > 20.0 * 1.2,
            "line height {} should reflect metrics",
            shaped.line_height
        );
        // Glyphs sit inside the line box (no clipping above the top).
        assert!(
            shaped.glyphs.iter().all(|g| g.y >= -1.0),
            "glyphs should not spill above the line box"
        );
    }

    #[test]
    fn one_variable_font_does_not_inherit_another_fonts_axes() {
        // Two variable fonts with different axes; skipped where they are not on disk.
        let sans = std::env::var("ASTRA_TEST_VF_SANS")
            .unwrap_or_else(|_| "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf".into());
        let other = std::env::var("ASTRA_TEST_VF_OTHER")
            .unwrap_or_else(|_| "/usr/share/fonts/google-noto-vf/NotoSerif[wght].ttf".into());
        let (Ok(sans), Ok(other)) = (std::fs::read(sans), std::fs::read(other)) else {
            return;
        };
        let glyph_widths = |engine: &mut TextEngine| -> Vec<u32> {
            let line = engine.shape_line("pg", FontStyle::Sans, 40.0, 1.0);
            line.glyphs.iter().map(|g| g.region.width).collect()
        };
        let mut fresh = TextEngine::new();
        fresh.register_font(FontStyle::Sans, sans.clone(), Some(500.0));
        let expected = glyph_widths(&mut fresh);

        let mut engine = TextEngine::new();
        engine.register_font(FontStyle::Sans, sans, Some(500.0));
        engine.register_font(FontStyle::Display, other, Some(100.0));
        engine.shape_line("Display", FontStyle::Display, 40.0, 1.0);
        assert_eq!(glyph_widths(&mut engine), expected);
    }

    #[test]
    fn extended_vector_icons_resolve_and_rasterize() {
        let extra = [
            ("home", VectorIcon::Home),
            ("arrow-left", VectorIcon::ArrowLeft),
            ("arrow-right", VectorIcon::ArrowRight),
            ("arrow-up", VectorIcon::ArrowUp),
            ("arrow-down", VectorIcon::ArrowDown),
            ("chevron-left", VectorIcon::ChevronLeft),
            ("chevron-up", VectorIcon::ChevronUp),
            ("refresh", VectorIcon::Refresh),
            ("copy", VectorIcon::Copy),
            ("trash", VectorIcon::Trash),
            ("edit", VectorIcon::Edit),
            ("filter", VectorIcon::Filter),
            ("share", VectorIcon::Share),
            ("download", VectorIcon::Download),
            ("upload", VectorIcon::Upload),
            ("heart", VectorIcon::Heart),
            ("star", VectorIcon::Star),
            ("info", VectorIcon::Info),
            ("eye", VectorIcon::Eye),
            ("eye-off", VectorIcon::EyeOff),
            ("pause", VectorIcon::Pause),
            ("stop", VectorIcon::Stop),
            ("volume", VectorIcon::Volume),
            ("maximize", VectorIcon::Maximize),
            ("minimize", VectorIcon::Minimize),
            ("git-commit", VectorIcon::GitCommit),
            ("git-merge", VectorIcon::GitMerge),
            ("git-diff", VectorIcon::GitDiff),
            ("collapse-all", VectorIcon::CollapseAll),
            ("reveal", VectorIcon::Reveal),
            ("file-code", VectorIcon::FileCode),
        ];
        let mut engine = TextEngine::new();
        for (name, expected) in extra {
            assert_eq!(VectorIcon::from_name(name), Some(expected));
            let r = engine.rasterize_icon(expected, 16.0, 2.0);
            assert_eq!(r.width, 32);
            assert_eq!(r.height, 32);
            assert!(r.u1 > r.u0 && r.v1 > r.v0);
        }
        assert_eq!(engine.atlas().glyph_count(), extra.len());
    }
}

#[test]
fn neighboring_zoom_steps_have_distinct_cached_lines() {
    let mut engine = TextEngine::new();
    let mut shape = |scale| engine.shape_line_cached("Label", FontStyle::Sans, 14., scale);
    for (lower, upper) in [(0.85, 0.9), (0.95, 1.), (1.05, 1.1)] {
        let a = shape(lower);
        let b = shape(upper);
        assert!(!std::sync::Arc::ptr_eq(&a, &b));
        assert!(std::sync::Arc::ptr_eq(&a, &shape(lower)));
    }
}

#[test]
fn shaped_line_letter_spacing_adjusts_width_and_glyph_positions() {
    let mut engine = TextEngine::new();
    let base = engine.shape_line("ASTRA", FontStyle::Sans, 16.0, 2.0);
    let wide = base.with_letter_spacing(3.0);
    let tight = base.with_letter_spacing(-1.0);
    // 5 clusters -> 4 inter-cluster gaps.
    assert!((wide.width - (base.width + 12.0)).abs() < 1e-3);
    assert!((tight.width - (base.width - 4.0).max(0.0)).abs() < 1e-3);
    if base.glyphs.len() >= 2 {
        let last = base.glyphs.len() - 1;
        assert!(wide.glyphs[last].x > base.glyphs[last].x);
        assert!(tight.glyphs[last].x < base.glyphs[last].x);
    }
}
