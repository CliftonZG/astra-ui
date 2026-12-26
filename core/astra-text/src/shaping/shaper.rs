//! System font discovery (`fontdb`), shaping (`rustybuzz`), and rasterization (`swash`).

use crate::atlas::{AtlasRegion, GlyphAtlas, GlyphKey};
use crate::cache::ShapeCache;
use crate::font_loader::{self, FontBytes, LoadedFont, PRIMARY_FONT_COUNT};
use crate::metrics::{fallback_heuristic_line, push_cluster, ShapedCluster};
use crate::shaping::mono_lut::{is_printable_ascii, AsciiMonoLut};
use rustybuzz::{Face as HbFace, Feature, UnicodeBuffer, Variation};
use std::sync::Arc;
use swash::scale::{Render, ScaleContext, Source as SwashSource};
use swash::zeno::Format;
use swash::FontRef;

/// Logical font family slot exposed to UI components.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontStyle {
    Sans,
    SansMedium,
    SansSemiBold,
    SansBold,
    Mono,
    MonoBold,
    MonoItalic,
    /// Headings and names in a brand display face. Falls back to `Sans` until one is registered.
    Display,
}

impl FontStyle {
    fn slot(self) -> u8 {
        match self {
            Self::Sans => 0,
            Self::SansBold => 1,
            Self::Mono => 2,
            Self::SansMedium => 3,
            Self::MonoBold => 4,
            Self::MonoItalic => 5,
            Self::Display => 6,
            Self::SansSemiBold => 7,
        }
    }
}

/// A font's logical baseline (from the top of the line box) and line-box height at `font_size_px`.
struct FontMetrics {
    baseline_logical: f32,
    line_height: f32,
}

/// Vertical metrics scaled to `font_size_px`, from the font's ascent/descent/line-gap. Falls back
/// to the old ratios when a font reports no usable ascent (degenerate or bitmap-only face).
fn font_metrics(face: &HbFace<'_>, font_size_px: f32) -> FontMetrics {
    let upem = face.units_per_em().max(1) as f32;
    let scale = font_size_px / upem;
    let ascent = face.ascender() as f32 * scale;
    let descent = face.descender() as f32 * scale; // negative in most fonts
    let line_gap = face.line_gap() as f32 * scale;
    if ascent <= 0.0 {
        return FontMetrics {
            baseline_logical: font_size_px * 0.88,
            line_height: font_size_px * 1.32,
        };
    }
    // Pad a short line box up to a comfortable minimum so single-line labels keep their rhythm,
    // then center the ascent-to-descent band within it.
    let content = ascent - descent;
    let line_height = (content + line_gap).max(font_size_px * 1.2);
    let baseline_logical = (line_height - content) * 0.5 + ascent;
    FontMetrics {
        baseline_logical,
        line_height,
    }
}

/// Sets the `wght` and `opsz` axes of a variable face (unknown axes are ignored by the shaper).
fn apply_variations(face: &mut HbFace<'_>, weight: Option<f32>, font_size_px: f32) {
    let opsz = Variation {
        tag: rustybuzz::ttf_parser::Tag::from_bytes(b"opsz"),
        value: font_size_px.clamp(6.0, 144.0),
    };
    if let Some(value) = weight {
        let wght = Variation {
            tag: rustybuzz::ttf_parser::Tag::from_bytes(b"wght"),
            value,
        };
        face.set_variations(&[wght, opsz]);
    } else {
        face.set_variations(&[opsz]);
    }
}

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

/// Unified text shaping and glyph rasterization engine backed by a GPU-ready [`GlyphAtlas`].
pub struct TextEngine {
    fonts: [Option<LoadedFont>; PRIMARY_FONT_COUNT],
    fallbacks: Vec<(u8, LoadedFont)>,
    mono_luts: [Option<AsciiMonoLut>; PRIMARY_FONT_COUNT],
    scale_ctx: ScaleContext,
    pub(crate) atlas: GlyphAtlas,
    atlas_epoch: u64,
    cache: ShapeCache,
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
            mono_luts: std::array::from_fn(|_| None),
            scale_ctx: ScaleContext::new(),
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
            mono_luts: std::array::from_fn(|_| None),
            scale_ctx: ScaleContext::new(),
            atlas: GlyphAtlas::default(),
            atlas_epoch: 0,
            cache: ShapeCache::default(),
        }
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

    /// Replaces the font bytes for `style` after validating with `rustybuzz` and `swash`.
    /// Clears cached lines and the glyph atlas and bumps [`Self::atlas_epoch`] on success.
    pub fn register_font_bytes(&mut self, style: FontStyle, bytes: Vec<u8>) -> bool {
        self.register_font(style, bytes, None)
    }

    /// Like [`Self::register_font_bytes`], rendering a variable font at `weight` on its `wght` axis
    /// (e.g. one variable file as Sans 500, SansMedium 600 and SansBold 700). `None`, or a font
    /// without that axis, uses the font's default instance.
    pub fn register_font(&mut self, style: FontStyle, bytes: Vec<u8>, weight: Option<f32>) -> bool {
        self.register_font_data(style, FontBytes::Vec(Arc::new(bytes)), weight)
    }

    /// Like [`Self::register_font`], sharing one `Arc<[u8]>` buffer across multiple weight slots
    /// so variable fonts (e.g. `SFNS.ttf`) are not duplicated in RAM per weight.
    pub fn register_font_shared(
        &mut self,
        style: FontStyle,
        bytes: Arc<[u8]>,
        weight: Option<f32>,
    ) -> bool {
        self.register_font_data(style, FontBytes::Slice(bytes), weight)
    }

    /// Like [`Self::register_font_shared`], accepting any caller-owned `Send + Sync` byte
    /// backing (such as a read-only `mmap` of an immutable OS system font file) so font bytes
    /// remain clean file-backed pages instead of dirty private heap memory.
    pub fn register_font_backing(
        &mut self,
        style: FontStyle,
        bytes: Arc<dyn AsRef<[u8]> + Send + Sync>,
        weight: Option<f32>,
    ) -> bool {
        self.register_font_data(style, FontBytes::Mapped(bytes), weight)
    }

    fn register_font_data(
        &mut self,
        style: FontStyle,
        bytes: FontBytes,
        weight: Option<f32>,
    ) -> bool {
        if HbFace::from_slice(&bytes, 0).is_none() || FontRef::from_index(&bytes, 0).is_none() {
            return false;
        }
        self.fonts[style.slot() as usize] = Some(LoadedFont {
            data: bytes,
            index: 0,
            weight: weight.filter(|w| w.is_finite()),
        });
        self.invalidate_font_caches();
        true
    }

    /// Loads `path` through the process-wide deduplicating font cache and registers it for `style`.
    pub fn register_font_file(
        &mut self,
        style: FontStyle,
        path: impl AsRef<std::path::Path>,
        weight: Option<f32>,
    ) -> bool {
        let Some(bytes) = font_loader::load_shared_font_file(path.as_ref()) else {
            return false;
        };
        self.register_font_data(style, bytes, weight)
    }

    /// The `wght` a primary slot renders at; fallback slots use their default instance.
    fn slot_weight(&self, slot: u8) -> Option<f32> {
        self.fonts.get(slot as usize)?.as_ref()?.weight
    }

    /// Appends a custom fallback font after validating with `rustybuzz` and `swash`.
    /// Returns `false` if the bytes are invalid or fallback slots are exhausted.
    pub fn add_fallback_font_bytes(&mut self, bytes: Vec<u8>) -> bool {
        if HbFace::from_slice(&bytes, 0).is_none() || FontRef::from_index(&bytes, 0).is_none() {
            return false;
        }
        let slot = font_loader::FALLBACK_SLOT_BASE.saturating_add(self.fallbacks.len() as u8);
        if slot >= crate::icons::ICON_FONT_SLOT.saturating_sub(1) {
            return false;
        }
        self.fallbacks.push((
            slot,
            LoadedFont {
                data: FontBytes::Vec(Arc::new(bytes)),
                index: 0,
                weight: None,
            },
        ));
        self.invalidate_font_caches();
        true
    }

    fn invalidate_font_caches(&mut self) {
        self.mono_luts = std::array::from_fn(|_| None);
        self.cache.clear_lines();
        self.atlas.clear();
        self.atlas_epoch = self.atlas_epoch.wrapping_add(1);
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
        let dpi = crate::raster_scale(scale_factor);
        let size_key = (font_size_px * 10.0).round() as u16;
        let dpi_key = (dpi * 1000.0).round() as u16;
        if let Some(hit) = self.cache.get_line(style, size_key, dpi_key, text) {
            return hit;
        }
        let epoch = self.atlas_epoch;
        let mut line = self.shape_line_uncached(text, style, font_size_px, dpi);
        if self.atlas_epoch != epoch {
            // The prefix still points into the erased atlas. Rebuild before caching.
            let retry_epoch = self.atlas_epoch;
            line = self.shape_line_uncached(text, style, font_size_px, dpi);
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

    fn shape_line_uncached(&mut self, text: &str, style: FontStyle, font_size_px: f32, dpi: f32) -> ShapedLine {
        self.shape_line_core(text, style, font_size_px, dpi, &[])
    }

    pub(crate) fn shape_line_core(
        &mut self,
        text: &str,
        style: FontStyle,
        font_size_px: f32,
        dpi: f32,
        features: &[Feature],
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
            if let Some(region) =
                self.rasterize_glyph(primary_slot, primary_swash, gid, baked_px, font_size_px, size_tenths)
            {
                let gx = cursor_x
                    + pos.x_offset as f32 * px_scale
                    + (region.left as f32 * glyph_scale) / dpi;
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
            cursor_x += pos.x_advance as f32 * px_scale;
            push_cluster(&mut clusters, cluster_start, cluster_end, x_before, cursor_x);
            i += 1;
        }

        ShapedLine { glyphs, clusters, width: cursor_x, line_height }
    }

    /// Measures the shaped advance width of `text` in logical pixels WITHOUT rasterizing
    /// glyphs or dirtying the GPU [`GlyphAtlas`].
    pub fn measure_width(&mut self, text: &str, style: FontStyle, font_size_px: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let size_key = (font_size_px * 10.0).round() as u16;
        if let Some(w) = self.cache.get_width(style, size_key, text) {
            return w;
        }
        let width = self.measure_width_no_raster(text, style, font_size_px);
        self.cache.insert_width(style, size_key, text, width);
        width
    }

    fn measure_width_no_raster(&self, text: &str, style: FontStyle, font_size_px: f32) -> f32 {
        let Some((slot, primary_data, primary_index)) = self.select_primary_font(style) else {
            return text.chars().count() as f32 * font_size_px * 0.55;
        };
        let Some(mut hb_face) = HbFace::from_slice(&primary_data, primary_index) else {
            return text.chars().count() as f32 * font_size_px * 0.55;
        };
        apply_variations(&mut hb_face, self.slot_weight(slot), font_size_px);
        let upem = hb_face.units_per_em().max(1) as f32;
        let px_scale = font_size_px / upem;
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        let shaped = rustybuzz::shape(&hb_face, &[], buffer);
        shaped
            .glyph_positions()
            .iter()
            .map(|p| p.x_advance as f32 * px_scale)
            .sum()
    }

    pub(crate) fn select_primary_font(&self, style: FontStyle) -> Option<(u8, FontBytes, u32)> {
        let preferred = style.slot() as usize;
        let fallback_order: &[usize] = match style {
            FontStyle::SansSemiBold => &[preferred, 3, 1, 0, 2, 4, 5, 6],
            _ => &[preferred, 0, 2, 1, 3, 7, 4, 5, 6],
        };
        for &idx in fallback_order {
            if let Some(font) = &self.fonts[idx] {
                return Some((idx as u8, font.data.clone(), font.index));
            }
        }
        self.fallbacks
            .first()
            .map(|(slot, font)| (*slot, font.data.clone(), font.index))
    }

    fn shape_fallback_cluster(
        &mut self,
        cluster_text: &str,
        params: FallbackShapeParams,
        cursor_x: &mut f32,
        glyphs: &mut Vec<PositionedGlyph>,
    ) -> bool {
        let FallbackShapeParams {
            skip_slot,
            font_size_px,
            raster_px,
            glyph_scale,
            dpi,
            size_tenths,
            baseline_logical,
            cluster_start,
        } = params;
        let Some(first_ch) = cluster_text.chars().next() else {
            return false;
        };

        let mut candidates: Vec<(u8, FontBytes, u32)> = Vec::new();
        for (slot, font) in &self.fallbacks {
            if *slot != skip_slot {
                candidates.push((*slot, font.data.clone(), font.index));
            }
        }
        for (idx, opt) in self.fonts.iter().enumerate() {
            let slot = idx as u8;
            if slot != skip_slot {
                if let Some(font) = opt {
                    candidates.push((slot, font.data.clone(), font.index));
                }
            }
        }

        let mut next_idx = 0usize;
        loop {
            while next_idx >= candidates.len() {
                let Some((slot, font)) = font_loader::load_next_fallback(self.fallbacks.len())
                else {
                    return false;
                };
                if slot != skip_slot {
                    candidates.push((slot, font.data.clone(), font.index));
                }
                self.fallbacks.push((slot, font));
            }
            let (slot, data, index) = candidates[next_idx].clone();
            next_idx += 1;
            let Some(mut fb_face) = HbFace::from_slice(&data, index) else {
                continue;
            };
            apply_variations(&mut fb_face, self.slot_weight(slot), font_size_px);
            if fb_face.glyph_index(first_ch).is_none() {
                continue;
            }
            let mut buffer = UnicodeBuffer::new();
            buffer.push_str(cluster_text);
            let shaped = rustybuzz::shape(&fb_face, &[], buffer);
            let infos = shaped.glyph_infos();
            let positions = shaped.glyph_positions();
            if infos.is_empty() || infos.iter().any(|g| g.glyph_id == 0) {
                continue;
            }

            let fb_upem = fb_face.units_per_em().max(1) as f32;
            let fb_px_scale = font_size_px / fb_upem;
            let fb_swash = FontRef::from_index(&data, index as usize);

            for (info, pos) in infos.iter().zip(positions.iter()) {
                let gid = info.glyph_id as u16;
                if let Some(region) =
                    self.rasterize_glyph(slot, fb_swash, gid, raster_px, font_size_px, size_tenths)
                {
                    let gx = *cursor_x
                        + pos.x_offset as f32 * fb_px_scale
                        + (region.left as f32 * glyph_scale) / dpi;
                    let gy = baseline_logical
                        - pos.y_offset as f32 * fb_px_scale
                        - (region.top as f32 * glyph_scale) / dpi;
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
                *cursor_x += pos.x_advance as f32 * fb_px_scale;
            }
            return true;
        }
    }

    fn rasterize_glyph(
        &mut self,
        font_slot: u8,
        swash_font: Option<FontRef<'_>>,
        glyph_id: u16,
        raster_px: f32,
        opsz_pt: f32,
        size_tenths: u16,
    ) -> Option<AtlasRegion> {
        let key = GlyphKey {
            font_slot,
            glyph_id,
            size_tenths,
        };
        if let Some(cached) = self.atlas.touch_and_get(&key) {
            return Some(cached);
        }
        let sf = swash_font?;
        let weight = self.slot_weight(font_slot);
        // swash keeps variation coordinates in the shared context between builders, so a glyph
        // of one variable font rendered after another inherited its axes (Mona Sans drawn
        // condensed after Oswald). Clear them on every build, then set this font's own.
        let mut builder = self
            .scale_ctx
            .builder(sf)
            .normalized_coords(std::iter::empty::<i16>())
            .size(raster_px)
            .hint(true);
        let opsz = opsz_pt.clamp(6.0, 144.0);
        if let Some(weight) = weight {
            builder = builder.variations([("wght", weight), ("opsz", opsz)]);
        } else {
            builder = builder.variations([("opsz", opsz)]);
        }
        let mut scaler = builder.build();
        let region = if let Some(img) = Render::new(&[SwashSource::Outline])
            .format(Format::Alpha)
            .render(&mut scaler, glyph_id)
        {
            self.insert_glyph_with_recycle(
                key,
                img.placement.width,
                img.placement.height,
                img.placement.left,
                img.placement.top,
                &img.data,
            )
        } else {
            EMPTY_REGION
        };
        Some(region)
    }

    fn shape_ascii_mono_fast(
        &mut self,
        text: &str,
        primary_slot: u8,
        primary_data: &[u8],
        primary_index: u32,
        font_size_px: f32,
        dpi: f32,
    ) -> Option<ShapedLine> {
        let slot_idx = primary_slot as usize;
        if self.mono_luts[slot_idx].is_none() {
            let weight = self.slot_weight(primary_slot);
            self.mono_luts[slot_idx] = AsciiMonoLut::build(primary_data, primary_index, weight);
        }
        let lut = self.mono_luts[slot_idx].clone()?;
        let (baseline_logical, line_height) = lut.vertical_metrics(font_size_px);
        let px_scale = lut.px_scale(font_size_px);
        let raster_px = (font_size_px * dpi).max(6.0);
        let baked_px = quantize_baked_px(raster_px);
        let glyph_scale = raster_px / baked_px;
        let size_tenths = (baked_px * 10.0).round() as u16;
        let primary_swash = FontRef::from_index(primary_data, primary_index as usize);

        let mut glyphs = Vec::with_capacity(text.len());
        let mut clusters = Vec::with_capacity(text.len());
        let mut cursor_x = 0.0_f32;
        for (idx, b) in text.bytes().enumerate() {
            let (gid, adv_upem) = lut.lookup(b)?;
            let x_before = cursor_x;
            if let Some(region) =
                self.rasterize_glyph(primary_slot, primary_swash, gid, baked_px, font_size_px, size_tenths)
            {
                if region.width > 0 && region.height > 0 {
                    let gx = cursor_x + (region.left as f32 * glyph_scale) / dpi;
                    let gy = baseline_logical - (region.top as f32 * glyph_scale) / dpi;
                    glyphs.push(PositionedGlyph {
                        region,
                        x: gx,
                        y: gy,
                        scale: glyph_scale,
                        byte_index: idx,
                    });
                }
            }
            cursor_x += adv_upem * px_scale;
            push_cluster(&mut clusters, idx, idx + 1, x_before, cursor_x);
        }
        Some(ShapedLine {
            glyphs,
            clusters,
            width: cursor_x,
            line_height,
        })
    }

    pub(crate) fn insert_glyph_with_recycle(
        &mut self,
        key: GlyphKey,
        gw: u32,
        gh: u32,
        left: i32,
        top: i32,
        mask: &[u8],
    ) -> AtlasRegion {
        if let Some(region) = self.atlas.insert(key, gw, gh, left, top, mask) {
            return region;
        }
        // Evict the coldest 25% batch first so hot UI/ASCII glyphs stay resident in the atlas.
        let evicted = self.atlas.evict_lru_batch(0.25);
        self.cache.clear_lines();
        self.atlas_epoch = self.atlas_epoch.saturating_add(1);
        if evicted > 0 {
            if let Some(region) = self.atlas.insert(key, gw, gh, left, top, mask) {
                return region;
            }
        }
        // Fall back to a full clear when cold slots are too fragmented or the glyph is oversized.
        self.atlas.clear();
        self.atlas
            .insert(key, gw, gh, left, top, mask)
            .unwrap_or(EMPTY_REGION)
    }
}

#[derive(Clone, Copy)]
struct FallbackShapeParams {
    skip_slot: u8,
    font_size_px: f32,
    raster_px: f32,
    glyph_scale: f32,
    dpi: f32,
    size_tenths: u16,
    baseline_logical: f32,
    cluster_start: usize,
}

/// Quantizes raster pixel size into coarse logarithmic steps so continuous pinch zoom
/// shares a small set of atlas bitmaps while `glyph_scale` preserves exact smooth sizing.
fn quantize_baked_px(raster_px: f32) -> f32 {
    let px = raster_px.max(6.0);
    let step = if px < 36.0 {
        1.0
    } else if px < 64.0 {
        4.0
    } else if px < 128.0 {
        8.0
    } else {
        16.0
    };
    ((px / step).round() * step).max(6.0)
}

const EMPTY_REGION: AtlasRegion = AtlasRegion {
    u0: 0.0,
    v0: 0.0,
    u1: 0.0,
    v1: 0.0,
    width: 0,
    height: 0,
    left: 0,
    top: 0,
};
