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

/// Bounding rectangle of texels modified since the last [`GlyphAtlas::clear_dirty`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasDirtyRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl AtlasDirtyRect {
    fn union(self, other: Self) -> Self {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = (self.x + self.width).max(other.x + other.width);
        let y1 = (self.y + self.height).max(other.y + other.height);
        Self {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        }
    }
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
    dirty_rect: Option<AtlasDirtyRect>,
}

impl Default for GlyphAtlas {
    fn default() -> Self {
        Self::new(ATLAS_SIZE, ATLAS_SIZE)
    }
}

impl GlyphAtlas {
    /// Creates an empty glyph atlas whose backing R8 pixel buffer is allocated lazily
    /// on the first non-empty glyph insertion (0 bytes for layout-only `TextEngine`s).
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(64);
        let h = height.max(64);
        Self {
            width: w,
            height: h,
            pixels: Vec::new(),
            regions: HashMap::new(),
            cursor_x: 1,
            cursor_y: 1,
            shelf_h: 0,
            dirty_rect: None,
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
        self.dirty_rect.is_some()
    }

    /// Returns the dirty bounding rectangle that needs GPU upload, if any.
    #[must_use]
    pub fn dirty_rect(&self) -> Option<AtlasDirtyRect> {
        self.dirty_rect
    }

    /// Clears the dirty flag after uploading the atlas to the GPU.
    pub fn clear_dirty(&mut self) {
        self.dirty_rect = None;
    }

    /// Resets the atlas shelf cursor, clears all packed regions and pixels, and marks it dirty.
    pub fn clear(&mut self) {
        self.regions.clear();
        self.cursor_x = 1;
        self.cursor_y = 1;
        self.shelf_h = 0;
        if self.pixels.is_empty() {
            self.dirty_rect = None;
        } else {
            self.pixels.fill(0);
            self.dirty_rect = Some(AtlasDirtyRect {
                x: 0,
                y: 0,
                width: self.width,
                height: self.height,
            });
        }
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
        let newly_allocated = self.pixels.is_empty();
        if newly_allocated {
            self.pixels
                .resize((self.width as usize) * (self.height as usize), 0);
        }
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
        let inserted = if newly_allocated {
            // First allocation must clear the full GPU texture so untouched texels start at zero.
            AtlasDirtyRect {
                x: 0,
                y: 0,
                width: self.width,
                height: self.height,
            }
        } else {
            AtlasDirtyRect {
                x: ox,
                y: oy,
                width: gw,
                height: gh,
            }
        };
        self.dirty_rect = Some(match self.dirty_rect {
            Some(prev) => prev.union(inserted),
            None => inserted,
        });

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_rect_tracks_minimal_union_and_resets_on_clear() {
        let mut atlas = GlyphAtlas::new(128, 128);
        assert!(atlas.pixels().is_empty());
        assert_eq!(atlas.dirty_rect(), None);
        assert!(!atlas.is_dirty());

        // First non-empty insert allocates the backing buffer and marks the full texture dirty once.
        let k0 = GlyphKey {
            font_slot: 0,
            glyph_id: 10,
            size_tenths: 140,
        };
        let _ = atlas.insert(k0, 4, 4, 0, 4, &[255; 16]);
        assert_eq!(
            atlas.dirty_rect(),
            Some(AtlasDirtyRect {
                x: 0,
                y: 0,
                width: 128,
                height: 128
            })
        );
        atlas.clear_dirty();
        assert_eq!(atlas.dirty_rect(), None);
        assert!(!atlas.is_dirty());

        let k1 = GlyphKey {
            font_slot: 0,
            glyph_id: 1,
            size_tenths: 140,
        };
        let _ = atlas.insert(k1, 6, 8, 0, 8, &[255; 48]);
        assert_eq!(
            atlas.dirty_rect(),
            Some(AtlasDirtyRect {
                x: 6,
                y: 1,
                width: 6,
                height: 8
            })
        );

        let k2 = GlyphKey {
            font_slot: 0,
            glyph_id: 2,
            size_tenths: 140,
        };
        let _ = atlas.insert(k2, 4, 10, 0, 10, &[255; 40]);
        assert_eq!(
            atlas.dirty_rect(),
            Some(AtlasDirtyRect {
                x: 6,
                y: 1,
                width: 11,
                height: 10
            })
        );

        atlas.clear_dirty();
        let k_empty = GlyphKey {
            font_slot: 0,
            glyph_id: 3,
            size_tenths: 140,
        };
        let _ = atlas.insert(k_empty, 0, 0, 0, 0, &[]);
        assert_eq!(atlas.dirty_rect(), None);

        atlas.clear();
        assert_eq!(
            atlas.dirty_rect(),
            Some(AtlasDirtyRect {
                x: 0,
                y: 0,
                width: 128,
                height: 128
            })
        );
    }
}
