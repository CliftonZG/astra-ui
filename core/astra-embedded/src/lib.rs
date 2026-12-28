//! LVGL-inspired `#![no_std]` embedded profile for Astra UI.
//!
//! Provides hardware display/input driver traits, strict memory budgets, stack-allocated
//! partial strip buffers, and a zero-allocation software renderer.
//!
//! # Example
//!
//! ```rust
//! use astra_embedded::{
//!     DisplayRegion, MemoryDisplayDriver, PixelFormat, RgbColor,
//!     SoftwarePartialRenderer, StaticDrawBuffer,
//! };
//!
//! let mut display = MemoryDisplayDriver::new(320, 240, PixelFormat::Rgb565);
//! let mut strip_buf: StaticDrawBuffer<2048> = StaticDrawBuffer::new();
//! let dirty = DisplayRegion::new(10, 10, 48, 16);
//! let bytes = SoftwarePartialRenderer::render_dirty_region(
//!     &mut display,
//!     &mut strip_buf,
//!     dirty,
//!     RgbColor::new(0, 0, 0),
//!     &[],
//! );
//! assert_eq!(bytes, 1536);
//! ```

#![cfg_attr(not(feature = "std"), no_std)]

pub mod display;
pub mod input;
pub mod memory;
pub mod renderer;
pub mod video;

pub use display::{
    DisplayDriver, DisplayRegion, MemoryDisplayDriver, PixelFormat, RefreshStrategy, Size,
};
pub use input::{EmbeddedInputEvent, HardwareButtonId, InputDeviceDriver, Point};
pub use memory::{AllocationError, MemoryBudget, StaticDrawBuffer};
pub use renderer::{EmbeddedOp, RgbColor, SoftwarePartialRenderer};
#[cfg(feature = "std")]
pub use video::encode_rle_rgb565_stream;
pub use video::{
    encode_rgb565_be, encode_rle_rgb565_frame, EmbeddedVideoDecoder, EmbeddedVideoFormat,
    EmbeddedVideoPlayer, RawRgb565VideoDecoder, RleRgb565VideoDecoder, VideoDecodeError,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_clock_region_transfers_one_percent_of_full_frame() {
        let mut display = MemoryDisplayDriver::new(320, 240, PixelFormat::Rgb565);
        assert_eq!(display.full_frame_bytes(), 153_600);

        let mut buf: StaticDrawBuffer<2048> = StaticDrawBuffer::new();
        let bytes = SoftwarePartialRenderer::render_dirty_region(
            &mut display,
            &mut buf,
            DisplayRegion::new(20, 20, 48, 16),
            RgbColor::new(12, 16, 22),
            &[EmbeddedOp::Text5x7 {
                x: 22,
                y: 22,
                text: "12:30",
                scale: 1,
                color: RgbColor::new(255, 255, 255),
            }],
        );
        assert_eq!(bytes, 1_536);
        assert_eq!(display.transfer_count, 1);
    }

    #[test]
    fn tiny_static_buffer_splits_dirty_region_into_strips() {
        let mut display = MemoryDisplayDriver::new(320, 240, PixelFormat::Rgb565);
        let mut buf: StaticDrawBuffer<512> = StaticDrawBuffer::new();
        let bytes = SoftwarePartialRenderer::render_dirty_region(
            &mut display,
            &mut buf,
            DisplayRegion::new(0, 0, 64, 16),
            RgbColor::new(0, 0, 0),
            &[],
        );
        assert_eq!(bytes, 2_048);
        assert_eq!(display.transfer_count, 4);
    }

    #[test]
    fn memory_budget_enforces_strict_cap() {
        let mut budget = MemoryBudget::new(1024);
        assert!(budget.try_reserve(768).is_ok());
        assert!(budget.try_reserve(512).is_err());
        assert_eq!(budget.used_bytes(), 768);
        budget.release(256);
        assert_eq!(budget.remaining_bytes(), 512);
    }
}
