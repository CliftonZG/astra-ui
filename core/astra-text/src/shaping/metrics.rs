//! Real font metrics, monospace cell metrics, OpenType feature toggles, and cluster hit-testing.

use crate::shaper::{FontStyle, ShapedLine, TextEngine};
use rustybuzz::ttf_parser::Tag;
use rustybuzz::{Face as HbFace, Feature};

/// Vertical metrics for a font face at a given logical `font_size` (in logical pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontMetrics {
    pub font_size: f32,
    pub ascent: f32,
    pub descent: f32,
    pub line_height: f32,
    pub baseline: f32,
    pub x_height: f32,
    pub cap_height: f32,
    pub units_per_em: u16,
}

impl FontMetrics {
    /// Optical center of capital letters and digits measured down from the top of the line box.
    #[must_use]
    pub fn cap_height_center(&self) -> f32 {
        (self.baseline - self.cap_height * 0.5).clamp(0.0, self.line_height)
    }

    /// Signed offset (`cap_height_center - line_height * 0.5`) to shift icons or badges onto
    /// the visual cap-height midline instead of the geometric line-box center.
    #[must_use]
    pub fn optical_center_offset(&self) -> f32 {
        self.cap_height_center() - self.line_height * 0.5
    }

    /// Top `y` coordinate for an icon of `icon_height` optically centered on a text line
    /// whose box starts at `line_top` (matching SwiftUI / SF Symbols cap-height alignment).
    #[must_use]
    pub fn optical_icon_y(&self, line_top: f32, icon_height: f32) -> f32 {
        line_top + self.cap_height_center() - icon_height * 0.5
    }

    /// Recommended icon bounding box size that matches this font's cap-height visually
    /// (SF Symbols `medium` scale ≈ `1.18 × cap_height`, clamped to positive px).
    #[must_use]
    pub fn optical_icon_size(&self) -> f32 {
        (self.cap_height * 1.18).max(1.0)
    }
}

/// Snapped monospace grid metrics for code editors and terminal cell grids.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonoCellMetrics {
    pub font_size: f32,
    pub cell_width: f32,
    pub line_height: f32,
    pub ascent: f32,
    pub descent: f32,
    pub baseline: f32,
}

/// OpenType shaping feature toggles (code ligatures & tabular numerals).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ShapeFeatures {
    /// Enable contextual alternates (`calt`) and standard ligatures (`liga`).
    pub ligatures: bool,
    /// Enable tabular figures (`tnum`) for aligned gutters, timers, and telemetry.
    pub tabular_nums: bool,
}

impl ShapeFeatures {
    /// Standard code editor ligatures (`calt=1`, `liga=1`).
    pub const CODE_LIGATURES: Self = Self {
        ligatures: true,
        tabular_nums: false,
    };

    /// Aligned tabular numerals (`tnum=1`) with ligatures disabled.
    pub const TABULAR: Self = Self {
        ligatures: false,
        tabular_nums: true,
    };

    /// Converts these flags into `rustybuzz` OpenType features.
    #[must_use]
    pub(crate) fn to_rustybuzz(self) -> [Feature; 3] {
        let lig = u32::from(self.ligatures);
        let tnum = u32::from(self.tabular_nums);
        [
            Feature::new(Tag::from_bytes(b"calt"), lig, ..),
            Feature::new(Tag::from_bytes(b"liga"), lig, ..),
            Feature::new(Tag::from_bytes(b"tnum"), tnum, ..),
        ]
    }
}

/// Byte-to-visual mapping for one shaped glyph cluster inside a [`ShapedLine`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapedCluster {
    /// Inclusive UTF-8 byte start in the source line.
    pub byte_start: usize,
    /// Exclusive UTF-8 byte end in the source line.
    pub byte_end: usize,
    /// Visual start X in logical pixels from the line origin.
    pub x_start: f32,
    /// Visual end X (`x_start + advance`) in logical pixels from the line origin.
    pub x_end: f32,
}

pub(crate) fn push_cluster(
    out: &mut Vec<ShapedCluster>,
    start: usize,
    end: usize,
    x0: f32,
    x1: f32,
) {
    if let Some(last) = out.last_mut() {
        if last.byte_start == start && last.byte_end == end {
            last.x_end = x1;
            return;
        }
    }
    out.push(ShapedCluster {
        byte_start: start,
        byte_end: end,
        x_start: x0,
        x_end: x1,
    });
}

pub(crate) fn fallback_heuristic_line(
    text: &str,
    font_size_px: f32,
    line_height: f32,
) -> ShapedLine {
    let cw = font_size_px * 0.55;
    let mut x = 0.0_f32;
    let mut clusters = Vec::with_capacity(text.len());
    for (idx, ch) in text.char_indices() {
        let next_x = x + cw;
        clusters.push(ShapedCluster {
            byte_start: idx,
            byte_end: idx + ch.len_utf8(),
            x_start: x,
            x_end: next_x,
        });
        x = next_x;
    }
    ShapedLine {
        glyphs: Vec::new(),
        clusters,
        width: x,
        line_height,
    }
}

impl ShapedLine {
    /// Maps a UTF-8 `byte_index` in the original line to its logical X coordinate.
    ///
    /// Interpolates linearly inside multi-byte ligature clusters and clamps cleanly to
    /// `[0.0, self.width]` so out-of-range offsets never panic.
    #[must_use]
    pub fn x_for_byte(&self, byte_index: usize) -> f32 {
        if self.clusters.is_empty() || byte_index == 0 {
            return 0.0;
        }
        let idx = self
            .clusters
            .partition_point(|c| c.byte_end <= byte_index);
        let Some(cluster) = self.clusters.get(idx) else {
            return self.width;
        };
        if byte_index <= cluster.byte_start {
            return cluster.x_start;
        }
        let span = cluster.byte_end.saturating_sub(cluster.byte_start);
        if span <= 1 {
            return cluster.x_start;
        }
        let frac = (byte_index - cluster.byte_start) as f32 / span as f32;
        cluster.x_start + (cluster.x_end - cluster.x_start) * frac.clamp(0.0, 1.0)
    }

    /// Maps a local logical X coordinate to the nearest UTF-8 cluster byte boundary.
    ///
    /// Uses binary search over shaped clusters and midpoint snapping for O(log N) hit-testing.
    #[must_use]
    pub fn byte_for_x(&self, x: f32) -> usize {
        if self.clusters.is_empty() || x <= 0.0 {
            return 0;
        }
        if x >= self.width {
            return self.clusters.last().map_or(0, |c| c.byte_end);
        }
        let idx = self.clusters.partition_point(|c| c.x_end <= x);
        let Some(cluster) = self.clusters.get(idx) else {
            return self.clusters.last().map_or(0, |c| c.byte_end);
        };
        let mid = (cluster.x_start + cluster.x_end) * 0.5;
        if x < mid {
            cluster.byte_start
        } else {
            cluster.byte_end
        }
    }
}

impl TextEngine {
    /// Returns real typographic metrics for `style` at `font_size_px` logical pixels.
    ///
    /// Falls back to clean proportional ratios when no system font is loaded.
    #[must_use]
    pub fn font_metrics(&self, style: FontStyle, font_size_px: f32) -> FontMetrics {
        let size = font_size_px.max(1.0);
        let fallback = FontMetrics {
            font_size: size,
            ascent: size * 0.88,
            descent: size * 0.24,
            line_height: size * 1.32,
            baseline: size * 0.88,
            x_height: size * 0.52,
            cap_height: size * 0.72,
            units_per_em: 1000,
        };
        let Some((_, data, index)) = self.select_primary_font(style) else {
            return fallback;
        };
        let Some(face) = HbFace::from_slice(&data, index) else {
            return fallback;
        };
        let upem_raw = face.units_per_em().max(1);
        let scale = size / upem_raw as f32;
        let upem = u16::try_from(upem_raw).unwrap_or(1000);
        let ascent = (f32::from(face.ascender()) * scale).max(size * 0.5);
        let descent = (f32::from(-face.descender()) * scale).max(size * 0.12);
        let gap = (f32::from(face.line_gap()) * scale).max(0.0);
        let line_height = (ascent + descent + gap).max(size * 1.2);
        let leading = (line_height - (ascent + descent)).max(0.0);
        let baseline = ascent + leading * 0.5;
        let x_height = face
            .x_height()
            .map_or(size * 0.52, |xh| (f32::from(xh) * scale).max(1.0));
        let cap_height = face
            .capital_height()
            .map_or(size * 0.72, |ch| (f32::from(ch) * scale).max(1.0));
        FontMetrics {
            font_size: size,
            ascent,
            descent,
            line_height,
            baseline,
            x_height,
            cap_height,
            units_per_em: upem,
        }
    }

    /// Computes physical-pixel-snapped monospace cell metrics for editors and terminals.
    #[must_use]
    pub fn mono_cell_metrics(&mut self, font_size_px: f32, scale_factor: f32) -> MonoCellMetrics {
        let dpi = crate::raster_scale(scale_factor);
        let metrics = self.font_metrics(FontStyle::Mono, font_size_px);
        let raw_w = self.measure_width("0", FontStyle::Mono, metrics.font_size);
        let cell_width = ((raw_w.max(metrics.font_size * 0.45) * dpi).round() / dpi).max(1.0);
        let line_height = ((metrics.line_height * dpi).ceil() / dpi).max(metrics.font_size);
        MonoCellMetrics {
            font_size: metrics.font_size,
            cell_width,
            line_height,
            ascent: metrics.ascent,
            descent: metrics.descent,
            baseline: metrics.baseline,
        }
    }

    /// Shapes a single line with explicit OpenType [`ShapeFeatures`] (ligatures / tabular numerals).
    #[must_use]
    pub fn shape_line_with_features(
        &mut self,
        text: &str,
        style: FontStyle,
        font_size_px: f32,
        scale_factor: f32,
        features: ShapeFeatures,
    ) -> ShapedLine {
        let dpi = crate::raster_scale(scale_factor);
        let rb_features = features.to_rustybuzz();
        let epoch = self.atlas_epoch();
        let mut line = self.shape_line_core(text, style, font_size_px, dpi, &rb_features);
        if self.atlas_epoch() != epoch {
            line = self.shape_line_core(text, style, font_size_px, dpi, &rb_features);
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_and_mono_cell_metrics_are_positive_and_snapped() {
        let mut engine = TextEngine::new();
        let fm = engine.font_metrics(FontStyle::Mono, 14.0);
        assert!(fm.ascent > 0.0 && fm.descent > 0.0);
        assert!(fm.line_height >= fm.ascent + fm.descent);
        assert!(fm.baseline > 0.0 && fm.baseline <= fm.line_height);

        let cell = engine.mono_cell_metrics(14.0, 2.0);
        assert!(cell.cell_width > 4.0 && cell.cell_width < 20.0);
        assert!((cell.cell_width * 2.0 - (cell.cell_width * 2.0).round()).abs() < 1e-4);
    }

    #[test]
    fn shaped_line_x_for_byte_and_byte_for_x_roundtrip_ascii_and_unicode() {
        let mut engine = TextEngine::new();
        let text = "fn main() -> u32";
        let shaped = engine.shape_line(text, FontStyle::Mono, 13.0, 2.0);
        assert_eq!(shaped.x_for_byte(0), 0.0);
        assert!((shaped.x_for_byte(text.len()) - shaped.width).abs() < 1e-3);
        assert_eq!(shaped.byte_for_x(-5.0), 0);
        assert_eq!(shaped.byte_for_x(shaped.width + 50.0), text.len());

        let mut prev_x = 0.0_f32;
        for (byte_idx, _) in text.char_indices() {
            let x = shaped.x_for_byte(byte_idx);
            assert!(x >= prev_x - 1e-4, "non-monotonic x at byte {byte_idx}: {x} < {prev_x}");
            prev_x = x;
            let hit = shaped.byte_for_x(x + 0.1);
            assert!(text.is_char_boundary(hit));
        }

        // Verify ligature feature shaping runs cleanly without panicking.
        let with_lig = engine.shape_line_with_features(
            "a -> b != c => d",
            FontStyle::Mono,
            13.0,
            2.0,
            ShapeFeatures::CODE_LIGATURES,
        );
        assert!(with_lig.width > 0.0);
        assert!(!with_lig.clusters.is_empty());
    }

    #[test]
    fn optical_icon_alignment_matches_cap_height_midline() {
        let fm = FontMetrics {
            font_size: 13.0,
            ascent: 11.4,
            descent: 3.1,
            line_height: 17.0,
            baseline: 12.6,
            x_height: 6.8,
            cap_height: 9.4,
            units_per_em: 1000,
        };
        let cap_mid = fm.cap_height_center();
        assert!((cap_mid - 7.9).abs() < 1e-4);
        // Cap midline sits above geometric line-box center (8.5).
        assert!(fm.optical_center_offset() < 0.0);
        // An icon of height 10.0 centers exactly on line_top + cap_mid.
        let icon_y = fm.optical_icon_y(100.0, 10.0);
        assert!((icon_y + 5.0 - (100.0 + cap_mid)).abs() < 1e-4);
        // Recommended SF-Symbols-like size scales from cap-height.
        assert!(fm.optical_icon_size() > fm.cap_height);
    }
}
