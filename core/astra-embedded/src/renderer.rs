//! Zero-allocation horizontal-strip partial software renderer for embedded displays.

use crate::display::{DisplayDriver, DisplayRegion};
use crate::memory::StaticDrawBuffer;

/// Compact 24-bit RGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Lightweight draw primitive consumed by [`SoftwarePartialRenderer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddedOp<'a> {
    FillRect {
        region: DisplayRegion,
        color: RgbColor,
    },
    StrokeRect {
        region: DisplayRegion,
        color: RgbColor,
    },
    Text5x7 {
        x: u32,
        y: u32,
        text: &'a str,
        scale: u32,
        color: RgbColor,
    },
}

/// Zero-allocation software renderer that rasterizes dirty regions in horizontal strips
/// sized automatically to fit inside a [`StaticDrawBuffer<N>`].
pub struct SoftwarePartialRenderer;

impl SoftwarePartialRenderer {
    /// Renders only `dirty` into `buf` in strips and flushes each strip to `driver`.
    /// Returns the total number of bytes transferred.
    pub fn render_dirty_region<const N: usize, D: DisplayDriver>(
        driver: &mut D,
        buf: &mut StaticDrawBuffer<N>,
        dirty: DisplayRegion,
        bg: RgbColor,
        ops: &[EmbeddedOp<'_>],
    ) -> u64 {
        let Some(clamped) = dirty.clamp(driver.resolution()) else {
            return 0;
        };
        let format = driver.pixel_format();
        let bpp = format.bytes_per_pixel();
        let row_bytes = (clamped.width as usize).saturating_mul(bpp);
        if row_bytes == 0 || N < row_bytes {
            return 0;
        }
        let max_strip_rows = (N / row_bytes).max(1) as u32;
        let mut transferred: u64 = 0;
        let mut y_offset = 0;

        while y_offset < clamped.height {
            let strip_h = (clamped.height - y_offset).min(max_strip_rows);
            let strip_y = clamped.y + y_offset;
            let byte_len = row_bytes * (strip_h as usize);
            let pixels = &mut buf.as_mut_slice()[..byte_len];

            for sy in 0..strip_h {
                let py = strip_y + sy;
                for sx in 0..clamped.width {
                    let px = clamped.x + sx;
                    let mut color = bg;
                    for op in ops {
                        if let Some(c) = sample_op(*op, px, py) {
                            color = c;
                        }
                    }
                    let idx = ((sy * clamped.width + sx) as usize) * bpp;
                    format.encode_rgb(color.r, color.g, color.b, 255, &mut pixels[idx..idx + bpp]);
                }
            }

            let strip_region = DisplayRegion::new(clamped.x, strip_y, clamped.width, strip_h);
            driver.present(strip_region, &buf.as_slice()[..byte_len]);
            transferred += byte_len as u64;
            y_offset += strip_h;
        }

        transferred
    }
}

fn sample_op(op: EmbeddedOp<'_>, px: u32, py: u32) -> Option<RgbColor> {
    match op {
        EmbeddedOp::FillRect { region, color } => {
            if px >= region.x
                && px < region.x + region.width
                && py >= region.y
                && py < region.y + region.height
            {
                Some(color)
            } else {
                None
            }
        }
        EmbeddedOp::StrokeRect { region, color } => {
            let in_x = px >= region.x && px < region.x + region.width;
            let in_y = py >= region.y && py < region.y + region.height;
            let on_edge = px == region.x
                || px + 1 == region.x + region.width
                || py == region.y
                || py + 1 == region.y + region.height;
            if in_x && in_y && on_edge {
                Some(color)
            } else {
                None
            }
        }
        EmbeddedOp::Text5x7 {
            x,
            y,
            text,
            scale,
            color,
        } => {
            let s = scale.max(1);
            let h = 7 * s;
            if py < y || py >= y + h || px < x {
                return None;
            }
            let rel_x = px - x;
            let cell_w = 6 * s;
            let char_idx = (rel_x / cell_w) as usize;
            let local_x = (rel_x % cell_w) / s;
            if local_x >= 5 {
                return None;
            }
            let ch = text.chars().nth(char_idx)?;
            let row = ((py - y) / s) as usize;
            let mask = glyph_5x7(ch)[row];
            if ((mask >> (4 - local_x)) & 1) == 1 {
                Some(color)
            } else {
                None
            }
        }
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        _ => [0x00; 7],
    }
}
