//! Rasterize externally laid-out glyphs through the normal font atlas.

use super::shaper::{PositionedGlyph, TextEngine};
use super::shaper_font::snap_subpixel_x;
use crate::font_loader::{FontBytes, FALLBACK_SLOT_BASE, PRIMARY_FONT_COUNT};
use std::sync::Arc;
use swash::FontRef;

impl TextEngine {
    /// Rasterize `(glyph ID, em size, (baseline x, baseline y))` in logical pixels
    /// without shaping. The font must be the same face used by the typesetter.
    /// Eight isolated faces fit between the primary and fallback slots. Invalid
    /// fonts, exhausted slots and runs too large for the atlas yield no glyphs.
    pub fn rasterize_glyph_run(
        &mut self,
        font: &Arc<[u8]>,
        positions: impl Iterator<Item = (u16, f32, (f32, f32))> + Clone,
        scale_factor: f32,
        light_on_dark: bool,
    ) -> Vec<PositionedGlyph> {
        let Some(face) = FontRef::from_index(font, 0) else {
            return Vec::new();
        };
        let Some(slot) = self.positioned_slot(font) else {
            return Vec::new();
        };
        let bytes = FontBytes::Slice(Arc::clone(font));
        let dpi = crate::raster_scale(scale_factor);
        let mut glyphs = Vec::with_capacity(positions.size_hint().0.min(4096));
        // Recycling invalidates earlier UVs. As for a shaped line, retry once.
        for _ in 0..2 {
            let epoch = self.atlas_epoch;
            for (id, size, (x, y)) in positions.clone() {
                let (x, y, px) = (x * dpi, y * dpi, size * dpi);
                if !x.is_finite() || !y.is_finite() || !px.is_finite() || px <= 0.0 {
                    continue;
                }
                // GlyphKey reserves the upper three bits for subpixel phase and polarity.
                let tenths = (px * 10.0).round().clamp(1.0, 8191.0) as u16;
                let baked = f32::from(tenths) * 0.1;
                let (left, phase) = snap_subpixel_x(x, baked);
                let Some(region) = self.rasterize_glyph(
                    slot,
                    &bytes,
                    0,
                    Some(face),
                    id,
                    baked,
                    size,
                    tenths,
                    phase,
                    light_on_dark,
                ) else {
                    continue;
                };
                if region.width > 0 && region.height > 0 {
                    let scale = px / baked;
                    glyphs.push(PositionedGlyph {
                        region,
                        x: (left + region.left as f32 * scale) / dpi,
                        y: (y.round() - region.top as f32 * scale) / dpi,
                        scale,
                        byte_index: 0,
                    });
                }
            }
            if self.atlas_epoch == epoch {
                break;
            }
            glyphs.clear();
        }
        glyphs
    }

    fn positioned_slot(&mut self, font: &Arc<[u8]>) -> Option<u8> {
        let first = PRIMARY_FONT_COUNT as u8;
        if let Some(i) = self
            .positioned_fonts
            .iter()
            .position(|f| Arc::ptr_eq(f, font) || f == font)
        {
            return Some(first + i as u8);
        }
        let next = first + self.positioned_fonts.len() as u8;
        if next >= FALLBACK_SLOT_BASE {
            return None;
        }
        self.positioned_fonts.push(Arc::clone(font));
        Some(next)
    }
}
