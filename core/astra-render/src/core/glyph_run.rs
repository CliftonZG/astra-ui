//! Glyphs positioned by a typesetter, including glyph variants with no Unicode value.

use serde::{Deserialize, Serialize};
use std::{fmt, sync::Arc};

/// A glyph ID in face zero of a font, at a baseline origin relative to the run.
/// Coordinates and the em size are logical pixels, with y increasing downwards.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Glyph {
    pub id: u16,
    pub x: f32,
    pub y: f32,
    pub font_size: f32,
}

/// A retained run carries the exact font used for layout. Share the same font
/// allocation across runs. Cloning or translating a run only clones two handles.
#[derive(Clone, Serialize, Deserialize)]
pub struct GlyphRun {
    pub font: Arc<[u8]>,
    pub glyphs: Arc<[Glyph]>,
}

impl GlyphRun {
    #[must_use]
    pub fn new(font: Arc<[u8]>, glyphs: Vec<Glyph>) -> Self {
        Self {
            font,
            glyphs: glyphs.into(),
        }
    }

    /// Glyph ID, em size and absolute baseline for device-scale rasterization.
    pub fn positions(
        &self,
        origin: (f32, f32),
    ) -> impl Iterator<Item = (u16, f32, (f32, f32))> + Clone + '_ {
        self.glyphs
            .iter()
            .map(move |g| (g.id, g.font_size, (origin.0 + g.x, origin.1 + g.y)))
    }
}

impl PartialEq for GlyphRun {
    fn eq(&self, other: &Self) -> bool {
        self.glyphs == other.glyphs
            && (Arc::ptr_eq(&self.font, &other.font) || self.font == other.font)
    }
}

impl fmt::Debug for GlyphRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GlyphRun")
            .field("font_len", &self.font.len())
            .field("glyphs", &self.glyphs)
            .finish()
    }
}
