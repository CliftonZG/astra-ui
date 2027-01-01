//! CPU/framebuffer partial-damage software backend bridging [`astra_render::DisplayList`]
//! and [`astra_render::FramePlan`] to any [`astra_embedded::DisplayDriver`] using a fixed-size
//! [`StaticDrawBuffer<N>`] (zero heap allocations during rendering).
//!
//! # Example
//!
//! ```rust
//! use astra_embedded::{MemoryDisplayDriver, PixelFormat, RgbColor, StaticDrawBuffer};
//! use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
//! use astra_render_software::SoftwareDisplayBackend;
//!
//! let mut driver = MemoryDisplayDriver::new(320, 240, PixelFormat::Rgb565);
//! let mut buf: StaticDrawBuffer<4096> = StaticDrawBuffer::new();
//! let mut list = DisplayList::new();
//! list.push(DrawCommand::FillRect {
//!     rect: Rect::new(10.0, 10.0, 48.0, 16.0),
//!     color: ColorRgba { r: 0.2, g: 0.5, b: 0.9, a: 1.0 },
//! });
//! let bytes = SoftwareDisplayBackend::flush_region(
//!     &mut driver,
//!     &mut buf,
//!     Rect::new(10.0, 10.0, 48.0, 16.0),
//!     RgbColor::new(0, 0, 0),
//!     &list,
//! );
//! assert_eq!(bytes, 1536);
//! ```

use astra_embedded::{
    DisplayDriver, DisplayRegion, EmbeddedOp, RgbColor, SoftwarePartialRenderer, StaticDrawBuffer,
};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};

pub mod golden;
pub mod raster;
#[cfg(feature = "text")]
mod text;
mod vector;
pub mod video;
pub use golden::{
    assert_golden, capture, capture_snapshot_like, maybe_update_golden, PixelDiff, SIZE_MISMATCH,
};
pub use raster::RgbaCanvas;
pub use video::{
    blit_rgb565_to_canvas, blit_rgba_to_canvas, compute_fit_rects, i420_to_rgba8, nv12_to_rgba8,
    place_video_overlay, punch_overlay_hole, remove_cached_video_surface, render_video_surface,
    rgb565_to_rgba8, sync_pending_video_frames, DrmOverlayError, DrmOverlayPlane,
    MockDrmOverlayPlane, OverlayFormat, OverlayPlaneConfig, OverlayPlaneRect, VideoConvertError,
    VideoFit,
};

/// Adapter driving any [`DisplayDriver`] from Astra's retained [`DisplayList`].
pub struct SoftwareDisplayBackend;

impl SoftwareDisplayBackend {
    /// Converts `list` primitives into [`EmbeddedOp`]s and flushes only `dirty` in zero-alloc strips.
    pub fn flush_region<const N: usize, D: DisplayDriver>(
        driver: &mut D,
        strip_buf: &mut StaticDrawBuffer<N>,
        dirty: Rect,
        bg: RgbColor,
        list: &DisplayList,
    ) -> u64 {
        let ops: Vec<EmbeddedOp<'_>> = list.commands.iter().filter_map(to_embedded_op).collect();
        let region = rect_to_display_region(dirty);
        SoftwarePartialRenderer::render_dirty_region(driver, strip_buf, region, bg, &ops)
    }

    /// Flushes multiple coalesced damage rectangles independently.
    pub fn flush_damage<const N: usize, D: DisplayDriver>(
        driver: &mut D,
        strip_buf: &mut StaticDrawBuffer<N>,
        damage_rects: &[Rect],
        bg: RgbColor,
        list: &DisplayList,
    ) -> u64 {
        let ops: Vec<EmbeddedOp<'_>> = list.commands.iter().filter_map(to_embedded_op).collect();
        let mut total = 0u64;
        for &rect in damage_rects {
            total += SoftwarePartialRenderer::render_dirty_region(
                driver,
                strip_buf,
                rect_to_display_region(rect),
                bg,
                &ops,
            );
        }
        total
    }
}

fn rect_to_display_region(r: Rect) -> DisplayRegion {
    let x = r.x.max(0.0).floor() as u32;
    let y = r.y.max(0.0).floor() as u32;
    let w = r.width.max(0.0).ceil() as u32;
    let h = r.height.max(0.0).ceil() as u32;
    DisplayRegion::new(x, y, w, h)
}

fn to_rgb(c: ColorRgba) -> RgbColor {
    RgbColor::new(
        (c.r.clamp(0.0, 1.0) * 255.0) as u8,
        (c.g.clamp(0.0, 1.0) * 255.0) as u8,
        (c.b.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn to_embedded_op(cmd: &DrawCommand) -> Option<EmbeddedOp<'_>> {
    match cmd {
        DrawCommand::FillRect { rect, color } | DrawCommand::RoundedRect { rect, color, .. } => {
            Some(EmbeddedOp::FillRect {
                region: rect_to_display_region(*rect),
                color: to_rgb(*color),
            })
        }
        DrawCommand::LinearGradient {
            rect,
            start_color,
            end_color,
            ..
        }
        | DrawCommand::RadialGradient {
            rect,
            inner_color: start_color,
            outer_color: end_color,
            ..
        } => {
            let mid = ColorRgba {
                r: (start_color.r + end_color.r) * 0.5,
                g: (start_color.g + end_color.g) * 0.5,
                b: (start_color.b + end_color.b) * 0.5,
                a: (start_color.a + end_color.a) * 0.5,
            };
            Some(EmbeddedOp::FillRect {
                region: rect_to_display_region(*rect),
                color: to_rgb(mid),
            })
        }
        DrawCommand::StrokeRect { rect, color, .. }
        | DrawCommand::RoundedBorder { rect, color, .. } => Some(EmbeddedOp::StrokeRect {
            region: rect_to_display_region(*rect),
            color: to_rgb(*color),
        }),
        DrawCommand::Hairline {
            x0,
            y0,
            x1,
            y1,
            color,
        } => {
            let rect = if (x1 - x0).abs() >= (y1 - y0).abs() {
                Rect::new(x0.min(*x1), *y0, (x1 - x0).abs(), 1.0)
            } else {
                Rect::new(*x0, y0.min(*y1), 1.0, (y1 - y0).abs())
            };
            Some(EmbeddedOp::FillRect {
                region: rect_to_display_region(rect),
                color: to_rgb(*color),
            })
        }
        DrawCommand::TextRun {
            origin,
            text,
            font_size,
            color,
        }
        | DrawCommand::StyledTextRun {
            origin,
            text,
            font_size,
            color,
            ..
        } => Some(EmbeddedOp::Text5x7 {
            x: origin.0.max(0.0) as u32,
            y: origin.1.max(0.0) as u32,
            text: text.as_str(),
            scale: (*font_size / 7.0).round().max(1.0) as u32,
            color: to_rgb(*color),
        }),
        DrawCommand::RichTextRun {
            origin,
            text,
            font_size,
            default_color,
            ..
        } => Some(EmbeddedOp::Text5x7 {
            x: origin.0.max(0.0) as u32,
            y: origin.1.max(0.0) as u32,
            text: text.as_str(),
            scale: (*font_size / 7.0).round().max(1.0) as u32,
            color: to_rgb(*default_color),
        }),
        DrawCommand::AlignedTextRun {
            rect,
            text,
            font_size,
            align,
            color,
            ..
        }
        | DrawCommand::TrackedTextRun {
            rect,
            text,
            font_size,
            align,
            color,
            ..
        } => {
            let scale = (*font_size / 7.0).round().max(1.0) as u32;
            let text_w = text.chars().count() as f32 * 6.0 * scale as f32;
            let text_h = 7.0 * scale as f32;
            let x = match align {
                astra_render::TextAlign::Start => rect.x,
                astra_render::TextAlign::Center => rect.x + (rect.width - text_w) * 0.5,
                astra_render::TextAlign::End => rect.x + rect.width - text_w,
            };
            let y = rect.y + (rect.height - text_h) * 0.5;
            Some(EmbeddedOp::Text5x7 {
                x: x.max(0.0) as u32,
                y: y.max(0.0) as u32,
                text: text.as_str(),
                scale,
                color: to_rgb(*color),
            })
        }
        DrawCommand::BackdropSurface { rect, material, .. } => {
            // Embedded/software profile automatically resolves every material to Opaque (zero blur cost).
            let astra_render::BackdropMaterial::Solid { color } = material.resolve_for(
                astra_render::EffectQuality::Opaque,
                astra_render::EffectPolicy::FollowGlobal,
            ) else {
                return None;
            };
            Some(EmbeddedOp::FillRect {
                region: rect_to_display_region(*rect),
                color: to_rgb(color),
            })
        }
        DrawCommand::Shadow {
            rect, blur, color, ..
        } => {
            let pad = blur.max(1.0) * 0.5;
            let expanded = Rect::new(
                rect.x - pad,
                rect.y - pad,
                rect.width + pad * 2.0,
                rect.height + pad * 2.0,
            );
            // Attenuate shadow color softly for CPU/embedded targets.
            let soft = ColorRgba {
                r: color.r * color.a * 0.5,
                g: color.g * color.a * 0.5,
                b: color.b * color.a * 0.5,
                a: 1.0,
            };
            Some(EmbeddedOp::FillRect {
                region: rect_to_display_region(expanded),
                color: to_rgb(soft),
            })
        }
        DrawCommand::SquircleRect { rect, color, .. } => Some(EmbeddedOp::FillRect {
            region: rect_to_display_region(*rect),
            color: to_rgb(*color),
        }),
        DrawCommand::MultiLinearGradient { rect, stops, .. }
        | DrawCommand::ConicGradient { rect, stops, .. } => Some(EmbeddedOp::FillRect {
            region: rect_to_display_region(*rect),
            color: to_rgb(astra_render::sample_gradient_stops(stops, 0.5)),
        }),
        DrawCommand::BorderSides { .. }
        | DrawCommand::InnerShadow { .. }
        | DrawCommand::GrainOverlay { .. }
        | DrawCommand::GradientMask { .. }
        | DrawCommand::PathFill { .. }
        | DrawCommand::PathStroke { .. }
        | DrawCommand::PushLayerBlend { .. } => None,
        DrawCommand::ChamferRect { rect, color, .. } => Some(EmbeddedOp::FillRect {
            region: rect_to_display_region(*rect),
            color: to_rgb(*color),
        }),
        DrawCommand::GlyphRun { .. }
        | DrawCommand::GradientTextRun { .. }
        | DrawCommand::RotatedTextRun { .. }
        | DrawCommand::Ripple { .. }
        | DrawCommand::Line { .. }
        | DrawCommand::CubicBezier { .. }
        | DrawCommand::Circle { .. }
        | DrawCommand::Icon { .. }
        | DrawCommand::ImageBlit { .. }
        | DrawCommand::RoundedImage { .. }
        | DrawCommand::VideoSurface { .. }
        | DrawCommand::PushClip { .. }
        | DrawCommand::PopClip
        | DrawCommand::PushLayer { .. }
        | DrawCommand::PopLayer => None,
    }
}
