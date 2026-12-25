//! Hardware display driver traits, pixel formats, refresh strategies, and simulator driver.

/// Display resolution in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

/// Rectangular dirty region in display coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl DisplayRegion {
    #[must_use]
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Clamps this region strictly inside `bounds`, returning `None` if empty.
    #[must_use]
    pub fn clamp(self, bounds: Size) -> Option<Self> {
        if self.x >= bounds.width || self.y >= bounds.height {
            return None;
        }
        let max_w = bounds.width - self.x;
        let max_h = bounds.height - self.y;
        let w = self.width.min(max_w);
        let h = self.height.min(max_h);
        if w == 0 || h == 0 {
            None
        } else {
            Some(Self::new(self.x, self.y, w, h))
        }
    }
}

/// Native hardware pixel encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    Rgb565,
    Rgb888,
    Rgba8888,
    Gray8,
    Mono1Bpp,
}

impl PixelFormat {
    /// Bytes occupied per pixel (1 byte minimum for byte-oriented strip buffers).
    #[must_use]
    pub const fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgb565 => 2,
            Self::Rgb888 => 3,
            Self::Rgba8888 => 4,
            Self::Gray8 | Self::Mono1Bpp => 1,
        }
    }

    /// Encodes a single sRGB pixel into `out` starting at offset `0`.
    pub fn encode_rgb(self, r: u8, g: u8, b: u8, a: u8, out: &mut [u8]) {
        match self {
            Self::Rgb565 => {
                if out.len() >= 2 {
                    let v: u16 = ((u16::from(r) >> 3) << 11)
                        | ((u16::from(g) >> 2) << 5)
                        | (u16::from(b) >> 3);
                    out[0] = (v >> 8) as u8;
                    out[1] = v as u8;
                }
            }
            Self::Rgb888 => {
                if out.len() >= 3 {
                    out[0] = r;
                    out[1] = g;
                    out[2] = b;
                }
            }
            Self::Rgba8888 => {
                if out.len() >= 4 {
                    out[0] = r;
                    out[1] = g;
                    out[2] = b;
                    out[3] = a;
                }
            }
            Self::Gray8 => {
                if !out.is_empty() {
                    let luma = (u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8;
                    out[0] = luma as u8;
                }
            }
            Self::Mono1Bpp => {
                if !out.is_empty() {
                    let luma = (u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8;
                    out[0] = if luma >= 128 { 0xFF } else { 0x00 };
                }
            }
        }
    }
}

/// Hardware panel refresh strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshStrategy {
    Full,
    Partial,
    EInkFast,
    EInkFull,
}

/// First-class hardware display controller contract (SPI, RGB, MIPI DSI, Memory LCD, e-paper).
pub trait DisplayDriver {
    fn resolution(&self) -> Size;
    fn pixel_format(&self) -> PixelFormat;
    fn refresh_strategy(&self) -> RefreshStrategy {
        RefreshStrategy::Partial
    }
    fn present(&mut self, region: DisplayRegion, pixels: &[u8]);
}

/// Zero-allocation SPI/framebuffer simulator recording exact transfer counts and byte totals.
pub struct MemoryDisplayDriver {
    resolution: Size,
    format: PixelFormat,
    strategy: RefreshStrategy,
    pub transfer_count: u64,
    pub bytes_transferred: u64,
    pub last_region: Option<DisplayRegion>,
}

impl MemoryDisplayDriver {
    #[must_use]
    pub const fn new(width: u32, height: u32, format: PixelFormat) -> Self {
        Self {
            resolution: Size { width, height },
            format,
            strategy: RefreshStrategy::Partial,
            transfer_count: 0,
            bytes_transferred: 0,
            last_region: None,
        }
    }

    pub fn reset_stats(&mut self) {
        self.transfer_count = 0;
        self.bytes_transferred = 0;
        self.last_region = None;
    }

    /// Full frame size in bytes for this display's resolution and pixel format.
    #[must_use]
    pub const fn full_frame_bytes(&self) -> u64 {
        (self.resolution.width as u64)
            * (self.resolution.height as u64)
            * (self.format.bytes_per_pixel() as u64)
    }
}

impl DisplayDriver for MemoryDisplayDriver {
    fn resolution(&self) -> Size {
        self.resolution
    }

    fn pixel_format(&self) -> PixelFormat {
        self.format
    }

    fn refresh_strategy(&self) -> RefreshStrategy {
        self.strategy
    }

    fn present(&mut self, region: DisplayRegion, pixels: &[u8]) {
        self.transfer_count += 1;
        self.bytes_transferred += pixels.len() as u64;
        self.last_region = Some(region);
    }
}
