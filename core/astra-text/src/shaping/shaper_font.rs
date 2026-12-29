//! Font style slots, metrics, variable-axis helpers, and cache-key packing for [`super::shaper`].

use crate::atlas::AtlasRegion;
use rustybuzz::{Face as HbFace, Variation};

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
    pub(super) fn slot(self) -> u8 {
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
pub(super) struct FontMetrics {
    pub(super) baseline_logical: f32,
    pub(super) line_height: f32,
}

/// Vertical metrics scaled to `font_size_px`, from the font's ascent/descent/line-gap. Falls back
/// to the old ratios when a font reports no usable ascent (degenerate or bitmap-only face).
pub(super) fn font_metrics(face: &HbFace<'_>, font_size_px: f32) -> FontMetrics {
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

/// Evaluates Apple AAT `trak` table (track 0) optical tracking in font units at `pt_size`.
pub(super) fn aat_tracking_upem(face: &HbFace<'_>, pt_size: f32) -> f32 {
    let Some(data) = face.raw_face().table(rustybuzz::ttf_parser::Tag::from_bytes(b"trak")) else {
        return 0.0;
    };
    if data.len() < 12 {
        return 0.0;
    }
    let horiz_off = u16::from_be_bytes([data[6], data[7]]) as usize;
    if horiz_off == 0 || horiz_off + 8 > data.len() {
        return 0.0;
    }
    let n_tracks = u16::from_be_bytes([data[horiz_off], data[horiz_off + 1]]) as usize;
    let n_sizes = u16::from_be_bytes([data[horiz_off + 2], data[horiz_off + 3]]) as usize;
    let size_off = u32::from_be_bytes([
        data[horiz_off + 4],
        data[horiz_off + 5],
        data[horiz_off + 6],
        data[horiz_off + 7],
    ]) as usize;
    if n_tracks == 0 || n_sizes == 0 || size_off + n_sizes * 4 > data.len() {
        return 0.0;
    }
    let mut val_off = None;
    for t in 0..n_tracks {
        let off = horiz_off + 8 + t * 8;
        if off + 8 > data.len() {
            break;
        }
        let track = i32::from_be_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]);
        if track == 0 {
            val_off = Some(u16::from_be_bytes([data[off + 6], data[off + 7]]) as usize);
            break;
        }
    }
    let Some(voff) = val_off else {
        return 0.0;
    };
    if voff + n_sizes * 2 > data.len() {
        return 0.0;
    }
    let size_at = |i: usize| -> f32 {
        let o = size_off + i * 4;
        i32::from_be_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as f32 / 65536.0
    };
    let val_at = |i: usize| -> f32 {
        let o = voff + i * 2;
        i16::from_be_bytes([data[o], data[o + 1]]) as f32
    };
    if pt_size <= size_at(0) {
        return val_at(0);
    }
    if pt_size >= size_at(n_sizes - 1) {
        return val_at(n_sizes - 1);
    }
    for i in 0..n_sizes - 1 {
        let s0 = size_at(i);
        let s1 = size_at(i + 1);
        if pt_size >= s0 && pt_size <= s1 {
            let t = if (s1 - s0).abs() < 1e-4 {
                0.0
            } else {
                (pt_size - s0) / (s1 - s0)
            };
            return val_at(i) + (val_at(i + 1) - val_at(i)) * t;
        }
    }
    0.0
}

#[inline]
pub(super) fn snap_subpixel_x(exact_px: f32, raster_px: f32) -> (f32, u8) {
    if raster_px <= 26.0 {
        let q = (exact_px * 4.0).round() as i32;
        (q.div_euclid(4) as f32, q.rem_euclid(4) as u8)
    } else {
        (exact_px.round(), 0)
    }
}

/// Sets the `wght` and `opsz` axes of a variable face (unknown axes are ignored by the shaper).
pub(super) fn apply_variations(face: &mut HbFace<'_>, weight: Option<f32>, font_size_px: f32) {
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


#[derive(Clone, Copy)]
pub(super) struct FallbackShapeParams {
    pub(super) skip_slot: u8,
    pub(super) font_size_px: f32,
    pub(super) raster_px: f32,
    pub(super) glyph_scale: f32,
    pub(super) dpi: f32,
    pub(super) size_tenths: u16,
    pub(super) baseline_logical: f32,
    pub(super) cluster_start: usize,
    pub(super) light_on_dark: bool,
}

/// Quantizes raster pixel size into coarse logarithmic steps so continuous pinch zoom
/// shares a small set of atlas bitmaps while `glyph_scale` preserves exact smooth sizing.
pub(super) fn quantize_baked_px(raster_px: f32) -> f32 {
    let px = raster_px.max(6.0);
    let step = if px <= 26.0 {
        1.0
    } else if px < 36.0 {
        2.0
    } else if px < 64.0 {
        4.0
    } else if px < 128.0 {
        8.0
    } else {
        16.0
    };
    ((px / step).round() * step).max(6.0)
}

#[inline]
pub(super) fn pack_line_size_key(font_size_px: f32, light_on_dark: bool) -> u16 {
    ((font_size_px * 10.0).round() as u16).min(0x7FFF) | (u16::from(light_on_dark) << 15)
}

#[inline]
pub(super) fn pack_glyph_size_tenths(size_tenths: u16, subpx_phase: u8, light_on_dark: bool) -> u16 {
    let phase = subpx_phase & 0x3;
    let polarity_bit = u16::from(light_on_dark) << 15;
    size_tenths.min(0x1FFF) | (u16::from(phase) << 13) | polarity_bit
}

pub(super) const EMPTY_REGION: AtlasRegion = AtlasRegion {
    u0: 0.0,
    v0: 0.0,
    u1: 0.0,
    v1: 0.0,
    width: 0,
    height: 0,
    left: 0,
    top: 0,
};

#[cfg(test)]
mod tests {
    use super::{pack_glyph_size_tenths, pack_line_size_key};

    #[test]
    fn size_bit_packing_saturates_without_wrapping_or_flipping_flags() {
        // Line cache key: 15-bit tenths + bit 15 polarity (> 3276.7px would wrap with `& 0x7FFF`).
        assert_eq!(pack_line_size_key(3277.0, false), 0x7FFF);
        assert_eq!(pack_line_size_key(4000.0, true), 0x7FFF | (1 << 15));
        assert_eq!(pack_line_size_key(100_000.0, false), 0x7FFF);
        assert_eq!(pack_line_size_key(100_000.0, true), 0xFFFF);

        // Glyph key: 13-bit tenths + bits 13..=14 phase + bit 15 polarity (> 819.1px wraps with `& 0x1FFF`).
        for phase in 0..=3u8 {
            for light_on_dark in [false, true] {
                let expected = 0x1FFF | (u16::from(phase) << 13) | (u16::from(light_on_dark) << 15);
                assert_eq!(pack_glyph_size_tenths(8192, phase, light_on_dark), expected);
                assert_eq!(pack_glyph_size_tenths(9000, phase, light_on_dark), expected);
                assert_eq!(pack_glyph_size_tenths(u16::MAX, phase, light_on_dark), expected);
            }
        }
    }
}
