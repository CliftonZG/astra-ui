//! Lazy 95-entry printable ASCII lookup table for monospace fonts so terminal cells,
//! numeric telemetry, line numbers, and plain code lines bypass `rustybuzz` shaping.

use rustybuzz::ttf_parser::Tag;
use rustybuzz::{Face as HbFace, Variation};

const ASCII_FIRST: u8 = 0x20;
const ASCII_LAST: u8 = 0x7E;
const ASCII_COUNT: usize = (ASCII_LAST - ASCII_FIRST + 1) as usize;

/// Precomputed glyph IDs and unscaled font metrics for printable ASCII (`0x20..=0x7E`).
#[derive(Debug, Clone)]
pub(crate) struct AsciiMonoLut {
    glyph_ids: [u16; ASCII_COUNT],
    advances: [f32; ASCII_COUNT],
    upem: f32,
    ascent: f32,
    descent: f32,
    line_gap: f32,
}

impl AsciiMonoLut {
    /// Builds the ASCII table once for a monospace font face. Returns `None` if the face
    /// cannot be parsed or lacks valid vertical metrics.
    pub(crate) fn build(data: &[u8], index: u32, weight: Option<f32>) -> Option<Self> {
        let mut face = HbFace::from_slice(data, index)?;
        if let Some(value) = weight {
            let tag = Tag::from_bytes(b"wght");
            face.set_variations(&[Variation { tag, value }]);
        }
        let upem = face.units_per_em().max(1) as f32;
        let ascent = face.ascender() as f32;
        let descent = face.descender() as f32;
        let line_gap = face.line_gap() as f32;

        let mut glyph_ids = [0u16; ASCII_COUNT];
        let mut advances = [0.0f32; ASCII_COUNT];
        for i in 0..ASCII_COUNT {
            let ch = (ASCII_FIRST + i as u8) as char;
            if let Some(gid) = face.glyph_index(ch) {
                glyph_ids[i] = gid.0;
                advances[i] = face.glyph_hor_advance(gid).unwrap_or(0) as f32;
            }
        }
        Some(Self {
            glyph_ids,
            advances,
            upem,
            ascent,
            descent,
            line_gap,
        })
    }

    /// Returns `(glyph_id, unscaled_advance)` if `byte` is printable ASCII with a valid glyph.
    #[inline]
    pub(crate) fn lookup(&self, byte: u8) -> Option<(u16, f32)> {
        if !(ASCII_FIRST..=ASCII_LAST).contains(&byte) {
            return None;
        }
        let idx = (byte - ASCII_FIRST) as usize;
        let gid = self.glyph_ids[idx];
        if gid == 0 {
            return None;
        }
        Some((gid, self.advances[idx]))
    }

    /// Computes `(baseline_logical, line_height)` scaled to `font_size_px`.
    #[inline]
    pub(crate) fn vertical_metrics(&self, font_size_px: f32) -> (f32, f32) {
        let scale = font_size_px / self.upem;
        let ascent = self.ascent * scale;
        let descent = self.descent * scale;
        let line_gap = self.line_gap * scale;
        if ascent <= 0.0 {
            return (font_size_px * 0.88, font_size_px * 1.32);
        }
        let content = ascent - descent;
        let line_height = (content + line_gap).max(font_size_px * 1.2);
        let baseline_logical = (line_height - content) * 0.5 + ascent;
        (baseline_logical, line_height)
    }

    #[inline]
    pub(crate) fn px_scale(&self, font_size_px: f32) -> f32 {
        font_size_px / self.upem
    }
}

/// Returns `true` when every byte is printable ASCII (`0x20..=0x7E`).
#[inline]
pub(crate) fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|b| (ASCII_FIRST..=ASCII_LAST).contains(&b))
}
