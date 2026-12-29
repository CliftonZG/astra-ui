//! Zero-allocation `#![no_std]` pull-based embedded video decoding and strip streaming.
//!
//! Designed for microcontrollers and resource-constrained displays (SPI TFT, MIPI DSI,
//! memory LCD) where full-frame buffers exceed SRAM. Decoders stream horizontal strips
//! directly into a [`StaticDrawBuffer<N>`] and flush only the video's [`DisplayRegion`].

mod rle;

use core::fmt;

use crate::display::{DisplayDriver, DisplayRegion, PixelFormat};
use crate::memory::{AllocationError, MemoryBudget, StaticDrawBuffer};

#[cfg(feature = "std")]
pub use rle::encode_rle_rgb565_stream;
pub use rle::{encode_rle_rgb565_frame, RleRgb565VideoDecoder};

/// Supported embedded video container/frame encodings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddedVideoFormat {
    /// Uncompressed big-endian RGB565 frames stored contiguously.
    RawRgb565,
    /// Run-length encoded big-endian RGB565 frames (`[u32_le len][count, hi, lo]...`).
    RleRgb565,
    /// Motion-JPEG frame stream (reserved for hardware/external JPEG decoders).
    Mjpeg,
}

/// Errors produced during embedded video decoding or strip streaming.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoDecodeError {
    /// Requested frame index is outside `0..frame_count`.
    InvalidFrameIndex { frame_idx: u32, frame_count: u32 },
    /// Requested strip lies outside the video frame dimensions.
    StripOutOfBounds {
        strip_y: u16,
        strip_h: u16,
        height: u16,
    },
    /// Destination strip buffer is smaller than the required byte count.
    BufferTooSmall { required: usize, available: usize },
    /// Input stream ended before a complete frame or header could be read.
    TruncatedData,
    /// Input stream violated format invariants (zero dimensions, zero FPS, invalid RLE run).
    CorruptStream,
    /// Decoder or driver does not support the requested format.
    UnsupportedFormat(EmbeddedVideoFormat),
    /// Strip buffer reservation exceeded the configured [`MemoryBudget`].
    MemoryBudgetExceeded(AllocationError),
}

impl fmt::Display for VideoDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::InvalidFrameIndex {
                frame_idx,
                frame_count,
            } => write!(f, "frame {frame_idx} out of range (count: {frame_count})"),
            Self::StripOutOfBounds {
                strip_y,
                strip_h,
                height,
            } => write!(
                f,
                "strip y={strip_y} h={strip_h} exceeds video height {height}"
            ),
            Self::BufferTooSmall {
                required,
                available,
            } => write!(
                f,
                "strip buffer too small: need {required} bytes, have {available}"
            ),
            Self::TruncatedData => f.write_str("truncated embedded video stream"),
            Self::CorruptStream => f.write_str("corrupt embedded video stream"),
            Self::UnsupportedFormat(fmt_kind) => {
                write!(f, "unsupported video format: {fmt_kind:?}")
            }
            Self::MemoryBudgetExceeded(err) => write!(
                f,
                "memory budget exceeded: requested {} bytes, available {}",
                err.requested, err.available
            ),
        }
    }
}

/// Encodes an 8-bit RGB color into big-endian RGB565 bytes matching [`PixelFormat::Rgb565`].
#[must_use]
pub const fn encode_rgb565_be(r: u8, g: u8, b: u8) -> [u8; 2] {
    let v: u16 = ((r as u16 >> 3) << 11) | ((g as u16 >> 2) << 5) | (b as u16 >> 3);
    [(v >> 8) as u8, v as u8]
}

/// Pull-based, zero-allocation video decoder that decodes horizontal RGB565 strips on demand.
pub trait EmbeddedVideoDecoder {
    /// Encoding format produced by this decoder.
    fn format(&self) -> EmbeddedVideoFormat;
    /// Frame width in pixels.
    fn width(&self) -> u16;
    /// Frame height in pixels.
    fn height(&self) -> u16;
    /// Frame rate numerator (e.g. `30` or `30000`).
    fn fps_num(&self) -> u32;
    /// Frame rate denominator (e.g. `1` or `1001`).
    fn fps_den(&self) -> u32;
    /// Total number of frames in the stream.
    fn frame_count(&self) -> u32;

    /// Decodes `strip_h` horizontal rows starting at `strip_y` from `frame_idx` into `dst_rgb565`.
    ///
    /// Returns the number of RGB565 bytes written (`width * strip_h * 2`).
    fn decode_strip(
        &mut self,
        frame_idx: u32,
        strip_y: u16,
        strip_h: u16,
        dst_rgb565: &mut [u8],
    ) -> Result<usize, VideoDecodeError>;
}

pub(crate) fn validate_strip_args(
    frame_idx: u32,
    frame_count: u32,
    width: u16,
    height: u16,
    strip_y: u16,
    strip_h: u16,
    dst_len: usize,
) -> Result<usize, VideoDecodeError> {
    if frame_idx >= frame_count {
        return Err(VideoDecodeError::InvalidFrameIndex {
            frame_idx,
            frame_count,
        });
    }
    let end_y = u32::from(strip_y) + u32::from(strip_h);
    if strip_h == 0 || end_y > u32::from(height) {
        return Err(VideoDecodeError::StripOutOfBounds {
            strip_y,
            strip_h,
            height,
        });
    }
    let required = usize::from(width) * usize::from(strip_h) * 2;
    if dst_len < required {
        return Err(VideoDecodeError::BufferTooSmall {
            required,
            available: dst_len,
        });
    }
    Ok(required)
}

/// Zero-allocation decoder for contiguous raw big-endian RGB565 frames in flash/MMIO/SD memory.
#[derive(Debug, Clone, Copy)]
pub struct RawRgb565VideoDecoder<'a> {
    data: &'a [u8],
    width: u16,
    height: u16,
    fps_num: u32,
    fps_den: u32,
    frame_count: u32,
}

impl<'a> RawRgb565VideoDecoder<'a> {
    /// Wraps a raw RGB565 byte slice containing one or more complete frames.
    pub fn new(
        data: &'a [u8],
        width: u16,
        height: u16,
        fps_num: u32,
        fps_den: u32,
    ) -> Result<Self, VideoDecodeError> {
        if width == 0 || height == 0 || fps_num == 0 || fps_den == 0 {
            return Err(VideoDecodeError::CorruptStream);
        }
        let frame_bytes = usize::from(width) * usize::from(height) * 2;
        let frames = data.len() / frame_bytes;
        if frames == 0 {
            return Err(VideoDecodeError::TruncatedData);
        }
        Ok(Self {
            data,
            width,
            height,
            fps_num,
            fps_den,
            frame_count: frames as u32,
        })
    }
}

impl EmbeddedVideoDecoder for RawRgb565VideoDecoder<'_> {
    fn format(&self) -> EmbeddedVideoFormat {
        EmbeddedVideoFormat::RawRgb565
    }
    fn width(&self) -> u16 {
        self.width
    }
    fn height(&self) -> u16 {
        self.height
    }
    fn fps_num(&self) -> u32 {
        self.fps_num
    }
    fn fps_den(&self) -> u32 {
        self.fps_den
    }
    fn frame_count(&self) -> u32 {
        self.frame_count
    }

    fn decode_strip(
        &mut self,
        frame_idx: u32,
        strip_y: u16,
        strip_h: u16,
        dst_rgb565: &mut [u8],
    ) -> Result<usize, VideoDecodeError> {
        let strip_bytes = validate_strip_args(
            frame_idx,
            self.frame_count,
            self.width,
            self.height,
            strip_y,
            strip_h,
            dst_rgb565.len(),
        )?;
        let row_bytes = usize::from(self.width) * 2;
        let frame_bytes = row_bytes * usize::from(self.height);
        let start = (frame_idx as usize) * frame_bytes + usize::from(strip_y) * row_bytes;
        let src = self
            .data
            .get(start..start + strip_bytes)
            .ok_or(VideoDecodeError::TruncatedData)?;
        dst_rgb565[..strip_bytes].copy_from_slice(src);
        Ok(strip_bytes)
    }
}

/// Stateful video player that tracks PTS, enforces [`MemoryBudget`], and streams only
/// the video's [`DisplayRegion`] in strips through a [`StaticDrawBuffer<N>`].
#[derive(Debug, Clone, Copy)]
pub struct EmbeddedVideoPlayer {
    region: DisplayRegion,
    elapsed_ms: u64,
    current_frame: u32,
    looping: bool,
    budget: MemoryBudget,
}

impl EmbeddedVideoPlayer {
    /// Creates a video player targeting `region` with a strict strip [`MemoryBudget`].
    #[must_use]
    pub const fn new(region: DisplayRegion, looping: bool, budget: MemoryBudget) -> Self {
        Self {
            region,
            elapsed_ms: 0,
            current_frame: 0,
            looping,
            budget,
        }
    }

    #[must_use]
    pub const fn region(&self) -> DisplayRegion {
        self.region
    }

    #[must_use]
    pub const fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms
    }

    #[must_use]
    pub const fn current_frame(&self) -> u32 {
        self.current_frame
    }

    #[must_use]
    pub const fn budget(&self) -> &MemoryBudget {
        &self.budget
    }

    pub fn budget_mut(&mut self) -> &mut MemoryBudget {
        &mut self.budget
    }

    /// Advances playback time by `delta_ms` and returns the resolved frame index.
    pub fn advance_ms<V: EmbeddedVideoDecoder>(&mut self, delta_ms: u64, decoder: &V) -> u32 {
        self.elapsed_ms = self.elapsed_ms.saturating_add(delta_ms);
        self.resolve_frame(decoder)
    }

    /// Seeks playback to an absolute presentation timestamp in milliseconds.
    pub fn seek_ms<V: EmbeddedVideoDecoder>(&mut self, pts_ms: u64, decoder: &V) -> u32 {
        self.elapsed_ms = pts_ms;
        self.resolve_frame(decoder)
    }

    fn resolve_frame<V: EmbeddedVideoDecoder>(&mut self, decoder: &V) -> u32 {
        let count = decoder.frame_count();
        if count == 0 {
            self.current_frame = 0;
            return 0;
        }
        let num = u128::from(self.elapsed_ms) * u128::from(decoder.fps_num());
        let den = 1000u128 * u128::from(decoder.fps_den().max(1));
        let raw_idx = (num / den) as u64;
        self.current_frame = if self.looping {
            (raw_idx % u64::from(count)) as u32
        } else {
            raw_idx.min(u64::from(count - 1)) as u32
        };
        self.current_frame
    }

    /// Renders only the video's [`DisplayRegion`] in zero-alloc strips to `driver`.
    ///
    /// Enforces `self.budget` before decoding each frame and releases the reservation
    /// afterward so `budget.peak_bytes()` tracks exact strip memory usage.
    pub fn present_current_frame<const N: usize, D: DisplayDriver, V: EmbeddedVideoDecoder>(
        &mut self,
        decoder: &mut V,
        driver: &mut D,
        strip_buf: &mut StaticDrawBuffer<N>,
    ) -> Result<u64, VideoDecodeError> {
        if driver.pixel_format() != PixelFormat::Rgb565 {
            return Err(VideoDecodeError::UnsupportedFormat(decoder.format()));
        }
        let Some(clamped) = self.region.clamp(driver.resolution()) else {
            return Ok(0);
        };
        let render_w = clamped.width.min(u32::from(decoder.width()));
        let render_h = clamped.height.min(u32::from(decoder.height()));
        if render_w == 0 || render_h == 0 {
            return Ok(0);
        }
        let row_bytes = usize::from(decoder.width()) * 2;
        if N < row_bytes {
            return Err(VideoDecodeError::BufferTooSmall {
                required: row_bytes,
                available: N,
            });
        }
        let effective_cap = N.min(self.budget.remaining_bytes());
        let max_strip_rows = (effective_cap / row_bytes).max(1) as u32;
        let reserve_bytes = (max_strip_rows as usize) * row_bytes;
        self.budget
            .try_reserve(reserve_bytes)
            .map_err(VideoDecodeError::MemoryBudgetExceeded)?;

        let result = self.stream_strips(
            decoder,
            driver,
            strip_buf,
            clamped,
            render_w,
            render_h,
            max_strip_rows,
        );
        self.budget.release(reserve_bytes);
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn stream_strips<const N: usize, D: DisplayDriver, V: EmbeddedVideoDecoder>(
        &self,
        decoder: &mut V,
        driver: &mut D,
        strip_buf: &mut StaticDrawBuffer<N>,
        clamped: DisplayRegion,
        render_w: u32,
        render_h: u32,
        max_strip_rows: u32,
    ) -> Result<u64, VideoDecodeError> {
        let mut transferred = 0u64;
        let mut y_off = 0u32;
        let full_w = u32::from(decoder.width());
        let dst_row_bytes = (render_w as usize) * 2;
        let src_row_bytes = (full_w as usize) * 2;

        while y_off < render_h {
            let strip_h = (render_h - y_off).min(max_strip_rows);
            let written = decoder.decode_strip(
                self.current_frame,
                y_off as u16,
                strip_h as u16,
                strip_buf.as_mut_slice(),
            )?;
            let present_bytes = if render_w == full_w {
                written
            } else {
                pack_cropped_rows(
                    strip_buf.as_mut_slice(),
                    src_row_bytes,
                    dst_row_bytes,
                    strip_h as usize,
                )
            };
            let strip_region = DisplayRegion::new(clamped.x, clamped.y + y_off, render_w, strip_h);
            driver.present(strip_region, &strip_buf.as_slice()[..present_bytes]);
            transferred += present_bytes as u64;
            y_off += strip_h;
        }
        Ok(transferred)
    }
}

fn pack_cropped_rows(
    buf: &mut [u8],
    src_row_bytes: usize,
    dst_row_bytes: usize,
    rows: usize,
) -> usize {
    for r in 1..rows {
        let src_start = r * src_row_bytes;
        buf.copy_within(src_start..src_start + dst_row_bytes, r * dst_row_bytes);
    }
    dst_row_bytes * rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::MemoryDisplayDriver;

    #[test]
    fn raw_video_streams_partial_region_in_strips() {
        let mut raw = [0u8; 16 * 8 * 2 * 2];
        let red = encode_rgb565_be(255, 0, 0);
        let blue = encode_rgb565_be(0, 0, 255);
        for px in raw[..256].as_chunks_mut::<2>().0 {
            px.copy_from_slice(&red);
        }
        for px in raw[256..].as_chunks_mut::<2>().0 {
            px.copy_from_slice(&blue);
        }

        let mut decoder = RawRgb565VideoDecoder::new(&raw, 16, 8, 30, 1).unwrap();
        let mut driver = MemoryDisplayDriver::new(320, 240, PixelFormat::Rgb565);
        let mut strip_buf: StaticDrawBuffer<64> = StaticDrawBuffer::new();
        let mut player =
            EmbeddedVideoPlayer::new(DisplayRegion::new(40, 20, 16, 8), true, MemoryBudget::new(128));

        let bytes = player
            .present_current_frame(&mut decoder, &mut driver, &mut strip_buf)
            .unwrap();
        assert_eq!(bytes, 256);
        assert_eq!(driver.transfer_count, 4);
        assert_eq!(driver.last_region, Some(DisplayRegion::new(40, 26, 16, 2)));
        assert_eq!(player.budget().used_bytes(), 0);
        assert_eq!(player.budget().peak_bytes(), 64);
        assert_eq!(player.advance_ms(34, &decoder), 1);
        assert_eq!(player.advance_ms(34, &decoder), 0);
    }

    #[test]
    fn memory_budget_blocks_undersized_video_allocation() {
        let raw = [0u8; 16 * 4 * 2];
        let mut decoder = RawRgb565VideoDecoder::new(&raw, 16, 4, 30, 1).unwrap();
        let mut driver = MemoryDisplayDriver::new(160, 120, PixelFormat::Rgb565);
        let mut strip_buf: StaticDrawBuffer<64> = StaticDrawBuffer::new();
        let mut player =
            EmbeddedVideoPlayer::new(DisplayRegion::new(0, 0, 16, 4), false, MemoryBudget::new(16));

        let err = player
            .present_current_frame(&mut decoder, &mut driver, &mut strip_buf)
            .unwrap_err();
        assert_eq!(
            err,
            VideoDecodeError::MemoryBudgetExceeded(AllocationError {
                requested: 32,
                available: 16,
            })
        );
        assert_eq!(driver.transfer_count, 0);
    }
}
