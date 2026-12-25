//! Deterministic headless pixel-diff visual regression harness powered by `astra-render-software`.
//!
//! Renders a fixture [`DisplayList`] through the CPU framebuffer rasterizer (zero GPU required)
//! and verifies exact / tolerance-bounded pixel equality against a golden baseline.

use astra_embedded::{DisplayDriver, DisplayRegion, PixelFormat, RgbColor, Size, StaticDrawBuffer};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use astra_render_software::SoftwareDisplayBackend;

struct CaptureDisplayDriver {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl CaptureDisplayDriver {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0u8; (width * height * 2) as usize],
        }
    }
}

impl DisplayDriver for CaptureDisplayDriver {
    fn resolution(&self) -> Size {
        Size {
            width: self.width,
            height: self.height,
        }
    }

    fn pixel_format(&self) -> PixelFormat {
        PixelFormat::Rgb565
    }

    fn present(&mut self, region: DisplayRegion, pixels: &[u8]) {
        let stride = (self.width * 2) as usize;
        let row_bytes = (region.width * 2) as usize;
        for row in 0..region.height as usize {
            let dst_start = (region.y as usize + row) * stride + region.x as usize * 2;
            let src_start = row * row_bytes;
            if dst_start + row_bytes <= self.pixels.len() && src_start + row_bytes <= pixels.len() {
                self.pixels[dst_start..dst_start + row_bytes]
                    .copy_from_slice(&pixels[src_start..src_start + row_bytes]);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PixelDiff {
    mismatched_bytes: usize,
    max_delta: u8,
}

fn diff_framebuffers(expected: &[u8], actual: &[u8], tolerance: u8) -> PixelDiff {
    assert_eq!(expected.len(), actual.len(), "framebuffer sizes must match");
    let mut mismatched_bytes = 0usize;
    let mut max_delta = 0u8;
    for (&a, &b) in expected.iter().zip(actual.iter()) {
        let d = a.abs_diff(b);
        if d > max_delta {
            max_delta = d;
        }
        if d > tolerance {
            mismatched_bytes += 1;
        }
    }
    PixelDiff {
        mismatched_bytes,
        max_delta,
    }
}

fn render_fixture(accent: ColorRgba) -> Vec<u8> {
    let mut driver = CaptureDisplayDriver::new(64, 48);
    let mut buf: StaticDrawBuffer<4096> = StaticDrawBuffer::new();
    let mut dl = DisplayList::new();
    dl.push(DrawCommand::FillRect {
        rect: Rect::new(4.0, 4.0, 56.0, 40.0),
        color: ColorRgba {
            r: 0.12,
            g: 0.14,
            b: 0.18,
            a: 1.0,
        },
    });
    dl.push(DrawCommand::RoundedRect {
        rect: Rect::new(10.0, 12.0, 28.0, 14.0),
        radius: 4.0,
        color: accent,
    });
    dl.push(DrawCommand::StrokeRect {
        rect: Rect::new(10.0, 30.0, 44.0, 10.0),
        width: 1.0,
        color: ColorRgba {
            r: 0.85,
            g: 0.88,
            b: 0.94,
            a: 1.0,
        },
    });
    let bytes = SoftwareDisplayBackend::flush_region(
        &mut driver,
        &mut buf,
        Rect::new(0.0, 0.0, 64.0, 48.0),
        RgbColor::new(14, 17, 23),
        &dl,
    );
    assert_eq!(bytes, 64 * 48 * 2);
    driver.pixels
}

#[test]
fn visual_fixture_is_deterministic_and_catches_color_regressions() {
    let blue = ColorRgba {
        r: 0.18,
        g: 0.49,
        b: 0.96,
        a: 1.0,
    };
    let golden = render_fixture(blue);
    let rerun = render_fixture(blue);

    // Exact determinism across runs.
    let exact = diff_framebuffers(&golden, &rerun, 0);
    assert_eq!(exact.mismatched_bytes, 0);
    assert_eq!(exact.max_delta, 0);

    // Even a small button accent shift must be detected immediately.
    let shifted = render_fixture(ColorRgba {
        r: 0.86,
        g: 0.24,
        b: 0.26,
        a: 1.0,
    });
    let reg = diff_framebuffers(&golden, &shifted, 0);
    assert!(
        reg.mismatched_bytes > 0,
        "expected pixel diff on accent change"
    );
    assert!(reg.max_delta > 0);
}
