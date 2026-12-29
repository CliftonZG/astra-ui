//! Font registration, fallback shaping, glyph rasterization, and atlas recycling for [`TextEngine`].

use super::shaper::{GlyphRasterRequest, PositionedGlyph, ShapedLine, TextEngine};
use super::shaper_font::{
    aat_tracking_upem, apply_variations, pack_glyph_size_tenths, quantize_baked_px, snap_subpixel_x,
    FallbackShapeParams, FontStyle, EMPTY_REGION,
};
use crate::atlas::{AtlasRegion, GlyphKey};
use crate::font_loader::{self, FontBytes, LoadedFont};
use crate::metrics::push_cluster;
use crate::shaping::mono_lut::AsciiMonoLut;
use rustybuzz::{Face as HbFace, UnicodeBuffer};
use std::sync::Arc;
use swash::scale::{Render, Source as SwashSource};
use swash::zeno::{Format, Vector as ZenoVector};
use swash::FontRef;

impl TextEngine {
    /// Clears cached lines and the glyph atlas and bumps [`Self::atlas_epoch`] on success.
    /// Replaces the font bytes for `style` after validating with `rustybuzz` and `swash`.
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
    pub(super) fn slot_weight(&self, slot: u8) -> Option<f32> {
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

    pub(super) fn shape_fallback_cluster(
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
            light_on_dark,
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
                let exact_px = (*cursor_x + pos.x_offset as f32 * fb_px_scale) * dpi;
                let (int_px, subpx_phase) = snap_subpixel_x(exact_px, raster_px);
                if let Some(region) = self.rasterize_glyph(
                    slot,
                    &data,
                    index,
                    fb_swash,
                    gid,
                    raster_px,
                    font_size_px,
                    size_tenths,
                    subpx_phase,
                    light_on_dark,
                ) {
                    let gx = (int_px + region.left as f32 * glyph_scale) / dpi;
                    let baseline_snapped =
                        ((baseline_logical - pos.y_offset as f32 * fb_px_scale) * dpi).round()
                            / dpi;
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
                *cursor_x += pos.x_advance as f32 * fb_px_scale;
            }
            return true;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn rasterize_glyph(
        &mut self,
        font_slot: u8,
        font_data: &FontBytes,
        font_index: u32,
        swash_font: Option<FontRef<'_>>,
        glyph_id: u16,
        raster_px: f32,
        opsz_pt: f32,
        size_tenths: u16,
        subpx_phase: u8,
        light_on_dark: bool,
    ) -> Option<AtlasRegion> {
        let phase = subpx_phase & 0x3;
        let key = GlyphKey {
            font_slot,
            glyph_id,
            size_tenths: pack_glyph_size_tenths(size_tenths, phase, light_on_dark),
        };
        if let Some(cached) = self.atlas.touch_and_get(&key) {
            return Some(cached);
        }
        let weight = self.slot_weight(font_slot);
        let subpx_offset_x = f32::from(phase) * 0.25;
        if let Some(rasterizer) = self.rasterizer.clone() {
            let req = GlyphRasterRequest {
                font_slot,
                font_bytes: font_data,
                font_index,
                weight,
                glyph_id,
                raster_px,
                opsz_pt,
                subpx_offset_x,
                light_on_dark,
            };
            if let Some(bmp) = rasterizer.rasterize(&req, &|| font_data.to_shared_bytes()) {
                let region = if bmp.width > 0 && bmp.height > 0 {
                    self.insert_glyph_with_recycle(
                        key,
                        bmp.width,
                        bmp.height,
                        bmp.left,
                        bmp.top,
                        &bmp.alpha,
                    )
                } else {
                    EMPTY_REGION
                };
                return Some(region);
            }
        }
        let sf = swash_font?;
        // swash keeps variation coordinates in the shared context between builders, so a glyph
        // of one variable font rendered after another inherited its axes (Mona Sans drawn
        // condensed after Oswald). Clear them on every build, then set this font's own.
        let mut builder = self
            .scale_ctx
            .builder(sf)
            .normalized_coords(std::iter::empty::<i16>())
            .size(raster_px)
            .hint(false);
        let opsz = opsz_pt.clamp(6.0, 144.0);
        if let Some(weight) = weight {
            builder = builder.variations([("wght", weight), ("opsz", opsz)]);
        } else {
            builder = builder.variations([("opsz", opsz)]);
        }
        let mut scaler = builder.build();
        let mut render = Render::new(&[SwashSource::Outline]);
        render
            .format(Format::Alpha)
            .offset(ZenoVector::new(subpx_offset_x, 0.0));
        let region = if let Some(img) = render.render(&mut scaler, glyph_id) {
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn shape_ascii_mono_fast(
        &mut self,
        text: &str,
        primary_slot: u8,
        primary_data: &FontBytes,
        primary_index: u32,
        font_size_px: f32,
        dpi: f32,
        light_on_dark: bool,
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
            let exact_px = cursor_x * dpi;
            let (int_px, subpx_phase) = snap_subpixel_x(exact_px, baked_px);
            if let Some(region) = self.rasterize_glyph(
                primary_slot,
                primary_data,
                primary_index,
                primary_swash,
                gid,
                baked_px,
                font_size_px,
                size_tenths,
                subpx_phase,
                light_on_dark,
            ) {
                if region.width > 0 && region.height > 0 {
                    let gx = (int_px + region.left as f32 * glyph_scale) / dpi;
                    let baseline_snapped = (baseline_logical * dpi).round() / dpi;
                    let gy = baseline_snapped - (region.top as f32 * glyph_scale) / dpi;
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
        let track_px = if matches!(style, FontStyle::Mono | FontStyle::MonoBold | FontStyle::MonoItalic) {
            0.0
        } else {
            aat_tracking_upem(&hb_face, font_size_px) * px_scale
        };
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(text);
        let shaped = rustybuzz::shape(&hb_face, &[], buffer);
        let positions = shaped.glyph_positions();
        let raw_w: f32 = positions.iter().map(|p| p.x_advance as f32 * px_scale).sum();
        raw_w + positions.len().saturating_sub(1) as f32 * track_px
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
}
