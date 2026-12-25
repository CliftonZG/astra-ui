//! Shelf-packed R8 alpha glyph atlas with incremental dirty-flag tracking for GPU upload.

use std::collections::HashMap;

/// Default atlas width and height in texels.
pub const ATLAS_SIZE: u32 = 1024;

/// Cache key uniquely identifying a rasterized glyph bitmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlyphKey {
    pub font_slot: u8,
    pub glyph_id: u16,
    pub size_tenths: u16,
}

/// UV coordinates and bearing metrics for a glyph inside [`GlyphAtlas`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtlasRegion {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
}

/// Single-channel (`R8`) shelf-packed texture atlas storing anti-aliased glyph coverage masks.
pub struct GlyphAtlas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    regions: HashMap<GlyphKey, AtlasRegion>,
    cursor_x: u32,
    cursor_y: u32,
    shelf_h: u32,
    dirty: bool,
}

impl Default for GlyphAtlas {
    fn default() -> Self {
        Self::new(ATLAS_SIZE, ATLAS_SIZE)
    }
}

impl GlyphAtlas {
    /// Creates an empty zero-initialized glyph atlas.
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(64);
        let h = height.max(64);
        Self {
            width: w,
            height: h,
            pixels: vec![0u8; (w as usize) * (h as usize)],
            regions: HashMap::new(),
            cursor_x: 1,
            cursor_y: 1,
            shelf_h: 0,
            dirty: true,
        }
    }

    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Raw `R8` coverage mask buffer suitable for uploading to a `wgpu::Texture`.
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Returns `true` when new glyphs were packed since the last [`Self::clear_dirty`].
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Clears the dirty flag after uploading the atlas to the GPU.
    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// Resets the atlas shelf cursor, clears all packed regions and pixels, and marks it dirty.
    pub fn clear(&mut self) {
        self.regions.clear();
        self.pixels.fill(0);
        self.cursor_x = 1;
        self.cursor_y = 1;
        self.shelf_h = 0;
        self.dirty = true;
    }

    /// Returns the number of distinct cached glyphs currently packed in the atlas.
    #[must_use]
    pub fn glyph_count(&self) -> usize {
        self.regions.len()
    }

    /// Looks up a previously packed glyph region.
    #[must_use]
    pub fn get(&self, key: &GlyphKey) -> Option<AtlasRegion> {
        self.regions.get(key).copied()
    }

    /// Inserts an alpha bitmap mask into the atlas, returning its UV region or `None` if full.
    pub fn insert(
        &mut self,
        key: GlyphKey,
        gw: u32,
        gh: u32,
        left: i32,
        top: i32,
        mask: &[u8],
    ) -> Option<AtlasRegion> {
        if let Some(&existing) = self.regions.get(&key) {
            return Some(existing);
        }
        if gw == 0 || gh == 0 {
            let empty = AtlasRegion {
                u0: 0.0,
                v0: 0.0,
                u1: 0.0,
                v1: 0.0,
                width: 0,
                height: 0,
                left,
                top,
            };
            self.regions.insert(key, empty);
            return Some(empty);
        }

        let pad = 1;
        if self.cursor_x + gw + pad >= self.width {
            self.cursor_x = 1;
            self.cursor_y += self.shelf_h + pad;
            self.shelf_h = 0;
        }
        if self.cursor_y + gh + pad >= self.height {
            return None;
        }

        let ox = self.cursor_x;
        let oy = self.cursor_y;
        for row in 0..gh {
            let dst_start = ((oy + row) * self.width + ox) as usize;
            let src_start = (row * gw) as usize;
            let src_end = (src_start + gw as usize).min(mask.len());
            if src_end > src_start {
                let len = src_end - src_start;
                self.pixels[dst_start..dst_start + len].copy_from_slice(&mask[src_start..src_end]);
            }
        }

        self.cursor_x += gw + pad;
        self.shelf_h = self.shelf_h.max(gh);
        self.dirty = true;

        let region = AtlasRegion {
            u0: ox as f32 / self.width as f32,
            v0: oy as f32 / self.height as f32,
            u1: (ox + gw) as f32 / self.width as f32,
            v1: (oy + gh) as f32 / self.height as f32,
            width: gw,
            height: gh,
            left,
            top,
        };
        self.regions.insert(key, region);
        Some(region)
    }
}
