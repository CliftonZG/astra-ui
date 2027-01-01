//! System font discovery (`fontdb`), shaping (`rustybuzz`), and rasterization (`swash`).

pub use super::shaper_font::FontStyle;
use super::shaper_font::{
    aat_tracking_upem, apply_variations, font_metrics, pack_line_size_key, quantize_baked_px,
    snap_subpixel_x, FallbackShapeParams, FontMetrics,
};
use crate::atlas::{AtlasRegion, GlyphAtlas};
use crate::cache::ShapeCache;
use crate::font_loader::{self, LoadedFont, PRIMARY_FONT_COUNT};
use crate::shaping::mono_lut::{is_printable_ascii, AsciiMonoLut};
use crate::metrics::{fallback_heuristic_line, push_cluster, ShapedCluster};
use rustybuzz::{Face as HbFace, Feature, UnicodeBuffer};
use std::sync::Arc;
use swash::scale::ScaleContext;
use swash::FontRef;

/// Shaped, rasterized glyph positioned in logical pixels relative to line origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionedGlyph {
    pub region: AtlasRegion,
    pub x: f32,
    pub y: f32,
    /// Scale factor applied to the cached atlas bitmap (`raster_px / baked_px`) for smooth zoom.
    pub scale: f32,
    /// UTF-8 byte offset of this glyph's cluster in the source line.
    pub byte_index: usize,
}

/// Result of shaping a single line of text.
#[derive(Debug, Clone, Default)]
pub struct ShapedLine {
    pub glyphs: Vec<PositionedGlyph>,
    pub clusters: Vec<ShapedCluster>,
    pub width: f32,
    pub line_height: f32,
}

impl ShapedLine {
    /// Returns a copy of this shaped line with `letter_spacing` (logical px) applied
    /// cumulatively between consecutive glyph clusters (positive widens, negative tightens).
    #[must_use]
    pub fn with_letter_spacing(&self, letter_spacing: f32) -> Self {
        let mut out = self.clone();
        out.apply_letter_spacing(letter_spacing);
        out
    }

    /// Applies `letter_spacing` (logical px) in-place between consecutive glyph clusters.
    pub fn apply_letter_spacing(&mut self, letter_spacing: f32) {
        if !letter_spacing.is_finite() || letter_spacing.abs() <= 1e-5 {
            return;
        }
        if !self.clusters.is_empty() {
            for g in &mut self.glyphs {
                let cluster_idx = self
                    .clusters
                    .iter()
                    .position(|c| g.byte_index >= c.byte_start && g.byte_index < c.byte_end)
                    .or_else(|| {
                        self.clusters
                            .iter()
                            .position(|c| c.byte_start == g.byte_index)
                    })
                    .unwrap_or(0);
                g.x += cluster_idx as f32 * letter_spacing;
            }
            for (idx, c) in self.clusters.iter_mut().enumerate() {
                let shift = idx as f32 * letter_spacing;
                c.x_start += shift;
                c.x_end += shift;
            }
            let gaps = self.clusters.len().saturating_sub(1);
            self.width = (self.width + gaps as f32 * letter_spacing).max(0.0);
        } else {
            let mut cluster_idx: usize = 0;
            let mut prev_byte: Option<usize> = None;
            for g in &mut self.glyphs {
                if let Some(pb) = prev_byte {
                    if g.byte_index != pb {
                        cluster_idx += 1;
                    }
                }
                prev_byte = Some(g.byte_index);
                g.x += cluster_idx as f32 * letter_spacing;
            }
            self.width = (self.width + cluster_idx as f32 * letter_spacing).max(0.0);
        }
    }
}

/// Rasterized 8-bit coverage bitmap and baseline-relative bearings for a single glyph.
#[derive(Debug, Clone)]
pub struct RasterizedGlyph {
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    pub alpha: Vec<u8>,
}

/// Parameters passed to a custom [`GlyphRasterizer`] on an atlas cache miss.
pub struct GlyphRasterRequest<'a> {
    pub font_slot: u8,
    pub font_bytes: &'a [u8],
    pub font_index: u32,
    pub weight: Option<f32>,
    pub glyph_id: u16,
    pub raster_px: f32,
    pub opsz_pt: f32,
    pub subpx_offset_x: f32,
    /// `true` when rasterizing light ink on a dark surface (e.g. Dark Mode), `false` for dark-on-light.
    pub light_on_dark: bool,
}

/// Pluggable platform-native glyph rasterizer (e.g. CoreText on macOS).
///
/// Returning `None` falls back to `astra-text`'s built-in `swash` outline rasterizer.
pub trait GlyphRasterizer: Send + Sync {
    fn rasterize(
        &self,
        req: &GlyphRasterRequest<'_>,
        retain_bytes: &dyn Fn() -> Arc<dyn AsRef<[u8]> + Send + Sync>,
    ) -> Option<RasterizedGlyph>;
}

/// Unified text shaping and glyph rasterization engine backed by a GPU-ready [`GlyphAtlas`].
pub struct TextEngine {
    pub(super) fonts: [Option<LoadedFont>; PRIMARY_FONT_COUNT],
    pub(super) fallbacks: Vec<(u8, LoadedFont)>,
    pub(super) positioned_fonts: Vec<Arc<[u8]>>,
    pub(super) mono_luts: [Option<AsciiMonoLut>; PRIMARY_FONT_COUNT],
    pub(super) scale_ctx: ScaleContext,
    pub(super) rasterizer: Option<Arc<dyn GlyphRasterizer>>,
    pub(crate) atlas: GlyphAtlas,
    pub(super) atlas_epoch: u64,
    pub(super) cache: ShapeCache,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEngine {
    /// Discovers system Sans, Medium/Bold Sans, Monospace (Regular/Bold/Italic), and fallback fonts.
    #[must_use]
    pub fn new() -> Self {
        let (fonts, fallbacks) = font_loader::load_system_fonts();
        Self {
            fonts,
            fallbacks,
            positioned_fonts: Vec::new(),
            mono_luts: std::array::from_fn(|_| None),
            scale_ctx: ScaleContext::new(),
            rasterizer: None,
            atlas: GlyphAtlas::default(),
            atlas_epoch: 0,
            cache: ShapeCache::default(),
        }
    }

    /// Creates a [`TextEngine`] with no eagerly loaded primary fonts (skips scanning all
    /// system fonts via `fontdb`). Use when the app explicitly registers its own font files
    /// via [`Self::register_font_file`]; lazy fallbacks still resolve on demand.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            fonts: std::array::from_fn(|_| None),
            fallbacks: Vec::new(),
            positioned_fonts: Vec::new(),
            mono_luts: std::array::from_fn(|_| None),
            scale_ctx: ScaleContext::new(),
            rasterizer: None,
            atlas: GlyphAtlas::default(),
            atlas_epoch: 0,
            cache: ShapeCache::default(),
        }
    }

    /// Installs or clears a platform-native [`GlyphRasterizer`] (e.g. macOS CoreText).
    /// Clears cached shaped lines and recycles the atlas so subsequent frames use the new backend.
    pub fn set_glyph_rasterizer(&mut self, rasterizer: Option<Arc<dyn GlyphRasterizer>>) {
        self.rasterizer = rasterizer;
        self.atlas.clear();
        self.atlas_epoch = self.atlas_epoch.wrapping_add(1);
        self.cache = ShapeCache::default();
    }

    /// Returns `true` when a custom [`GlyphRasterizer`] is installed.
    #[must_use]
    pub fn has_glyph_rasterizer(&self) -> bool {
        self.rasterizer.is_some()
    }

    /// Borrows the internal [`GlyphAtlas`] for GPU upload checks.
    #[must_use]
    pub fn atlas(&self) -> &GlyphAtlas {
        &self.atlas
    }

    /// Mutably borrows the internal [`GlyphAtlas`] (e.g., to call `clear_dirty`).
    pub fn atlas_mut(&mut self) -> &mut GlyphAtlas {
        &mut self.atlas
    }

    /// Monotonically increasing counter incremented each time the glyph atlas is recycled.
    #[must_use]
    pub fn atlas_epoch(&self) -> u64 {
        self.atlas_epoch
    }

    /// Returns `true` if at least one usable system font was discovered.
    #[must_use]
    pub fn has_fonts(&self) -> bool {
        self.fonts.iter().any(Option::is_some) || !self.fallbacks.is_empty()
    }

    /// Returns the number of discovered fallback fonts in the multi-font chain.
    #[must_use]
    pub fn fallback_count(&self) -> usize {
        self.fallbacks.len()
    }

    /// Returns a cloned `Arc` to the raw bytes currently bound to `style`, if loaded.
    #[must_use]
    pub fn primary_font_bytes(&self, style: FontStyle) -> Option<Arc<[u8]>> {
        self.fonts[style.slot() as usize]
            .as_ref()
            .map(|f| f.data.to_arc_slice())
    }

    /// Returns total [`Self::shape_line`] / [`Self::shape_line_cached`] cache hits.
    #[must_use]
    pub fn shape_cache_hits(&self) -> u64 {
        self.cache.hits
    }

    /// Returns total [`Self::shape_line`] / [`Self::shape_line_cached`] cache misses.
    #[must_use]
    pub fn shape_cache_misses(&self) -> u64 {
        self.cache.misses
    }

    /// Shapes a single line of text at `font_size_px` logical pixels and `scale_factor` DPI,
    /// returning a zero-clone `Arc<ShapedLine>` from the bounded O(1) cache on hits.
    pub fn shape_line_cached(
        &mut self,
        text: &str,
        style: FontStyle,
        font_size_px: f32,
        scale_factor: f32,
    ) -> Arc<ShapedLine> {
        self.shape_line_cached_polarity(text, style, font_size_px, scale_factor, false)
    }

    /// Polarity-aware variant of [`Self::shape_line_cached`] so platform rasterizers (CoreText)
    /// can emit exact light-on-dark vs dark-on-light stem smoothing without shader halo inflation.
    pub fn shape_line_cached_polarity(
        &mut self,
        text: &str,
        style: FontStyle,
        font_size_px: f32,
        scale_factor: f32,
        light_on_dark: bool,
    ) -> Arc<ShapedLine> {
        let dpi = crate::raster_scale(scale_factor);
        let size_key = pack_line_size_key(font_size_px, light_on_dark);
        let dpi_key = (dpi * 1000.0).round() as u16;
        if let Some(hit) = self.cache.get_line(style, size_key, dpi_key, text) {
            return hit;
        }
        let epoch = self.atlas_epoch;
        let mut line =
            self.shape_line_core_polarity(text, style, font_size_px, dpi, &[], light_on_dark);
        if self.atlas_epoch != epoch {
            // The prefix still points into the erased atlas. Rebuild before caching.
            let retry_epoch = self.atlas_epoch;
            line =
                self.shape_line_core_polarity(text, style, font_size_px, dpi, &[], light_on_dark);
            if self.atlas_epoch != retry_epoch {
                // An oversized run cannot fit. Preserve metrics without publishing stale UVs.
                line.glyphs.clear();
                return Arc::new(line);
            }
        }
        let shaped = Arc::new(line);
        self.cache
            .insert_line(style, size_key, dpi_key, text, Arc::clone(&shaped));
        shaped
    }

    /// Shapes a single line of text at `font_size_px` logical pixels and `scale_factor` DPI.
    pub fn shape_line(&mut self, text: &str, style: FontStyle, font_size_px: f32, scale_factor: f32) -> ShapedLine {
        (*self.shape_line_cached(text, style, font_size_px, scale_factor)).clone()
    }

    pub(crate) fn shape_line_core(
        &mut self,
        text: &str,
        style: FontStyle,
        font_size_px: f32,
        dpi: f32,
        features: &[Feature],
    ) -> ShapedLine {
        self.shape_line_core_polarity(text, style, font_size_px, dpi, features, false)
    }

    fn shape_line_core_polarity(
        &mut self,
        text: &str,
        style: FontStyle,
        font_size_px: f32,
        dpi: f32,
        features: &[Feature],
        light_on_dark: bool,
    ) -> ShapedLine {
        // Heuristic metrics only until the font is loaded; then the font's own ascent/descent win.
        let mut line_height = font_size_px * 1.32;
        if text.is_empty() {
            return ShapedLine { glyphs: Vec::new(), clusters: Vec::new(), width: 0.0, line_height };
        }

        let Some((primary_slot, primary_data, primary_index)) = self.select_primary_font(style) else {
            return fallback_heuristic_line(text, font_size_px, line_height);
        };

        // Fast path: printable ASCII monospace lines skip `rustybuzz` shaping & `HbFace` parsing.
        if features.is_empty()
            && matches!(style, FontStyle::Mono | FontStyle::MonoBold | FontStyle::MonoItalic)
            && (primary_slot as usize) < PRIMARY_FONT_COUNT
            && is_printable_ascii(text)
        {
            if let Some(fast) = self.shape_ascii_mono_fast(
                text,
                primary_slot,
                &primary_data,
                primary_index,
                font_size_px,
                dpi,
                light_on_dark,
            ) {
                return fast;
            }
        }

        let Some(mut hb_face) = HbFace::from_slice(&primary_data, primary_index) else {
            return ShapedLine { glyphs: Vec::new(), clusters: Vec::new(), width: 0.0, line_height };
        };
        apply_variations(&mut hb_face, self.slot_weight(primary_slot), font_size_px);

        let upem = hb_face.units_per_em().max(1) as f32;
        let px_scale = font_size_px / upem;
        let track_px = if matches!(style, FontStyle::Mono | FontStyle::MonoBold | FontStyle::MonoItalic) {
            0.0
        } else {
            aat_tracking_upem(&hb_face, font_size_px) * px_scale
        };
        let raster_px = (font_size_px * dpi).max(6.0);
        let baked_px = quantize_baked_px(raster_px);
        let glyph_scale = raster_px / baked_px;
        let size_tenths = (baked_px * 10.0).round() as u16;
        // The baseline and line box come from the font's vertical metrics, not fixed ratios, so a
        // font whose ascent/descent differ from the system sans (Mona Sans, Oswald) centers on its
        // real cap height instead of sitting high or low in a button or row.
        let FontMetrics {
            baseline_logical,
            line_height: metric_line,
        } = font_metrics(&hb_face, font_size_px);
        line_height = metric_line;

        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        let shaped = rustybuzz::shape(&hb_face, features, buffer);
        let infos = shaped.glyph_infos();
        let positions = shaped.glyph_positions();

        let primary_swash = FontRef::from_index(&primary_data, primary_index as usize);
        let mut cursor_x = 0.0_f32;
        let mut glyphs = Vec::with_capacity(infos.len());
        let mut clusters = Vec::with_capacity(infos.len());

        let mut i = 0;
        while i < infos.len() {
            let info = &infos[i];
            let pos = &positions[i];
            let cluster_start = (info.cluster as usize).min(text.len());
            let mut cluster_end = text.len();
            for next in &infos[i + 1..] {
                let c = next.cluster as usize;
                if c > cluster_start && c <= text.len() {
                    cluster_end = c;
                    break;
                }
            }
            let x_before = cursor_x;
            if info.glyph_id == 0 {
                while i + 1 < infos.len()
                    && infos[i + 1].cluster == info.cluster
                    && infos[i + 1].glyph_id == 0
                {
                    i += 1;
                }
                let cluster_text = text.get(cluster_start..cluster_end).unwrap_or("");
                if !cluster_text.is_empty()
                    && self.shape_fallback_cluster(
                        cluster_text,
                        FallbackShapeParams {
                            skip_slot: primary_slot,
                            font_size_px,
                            raster_px: baked_px,
                            glyph_scale,
                            dpi,
                            size_tenths,
                            baseline_logical,
                            cluster_start,
                            light_on_dark,
                        },
                        &mut cursor_x,
                        &mut glyphs,
                    )
                {
                    push_cluster(&mut clusters, cluster_start, cluster_end, x_before, cursor_x);
                    i += 1;
                    continue;
                }
            }

            let gid = info.glyph_id as u16;
            let exact_px = (cursor_x + pos.x_offset as f32 * px_scale) * dpi;
            let (int_px, subpx_phase) = snap_subpixel_x(exact_px, baked_px);
            if let Some(region) = self.rasterize_glyph(
                primary_slot,
                &primary_data,
                primary_index,
                primary_swash,
                gid,
                baked_px,
                font_size_px,
                size_tenths,
                subpx_phase,
                light_on_dark,
            ) {
                let gx = (int_px + region.left as f32 * glyph_scale) / dpi;
                let baseline_snapped =
                    ((baseline_logical - pos.y_offset as f32 * px_scale) * dpi).round() / dpi;
                let gy = baseline_snapped - (region.top as f32 * glyph_scale) / dpi;
                if region.width > 0 && region.height > 0 {
                    glyphs.push(PositionedGlyph {
                        region,
                        x: gx,
                        y: gy,
                        scale: glyph_scale,
                        byte_index: cluster_start,
                    });
                }
            }
            cursor_x += pos.x_advance as f32 * px_scale + if i + 1 < infos.len() { track_px } else { 0.0 };
            push_cluster(&mut clusters, cluster_start, cluster_end, x_before, cursor_x);
            i += 1;
        }

        ShapedLine { glyphs, clusters, width: cursor_x, line_height }
    }

}
