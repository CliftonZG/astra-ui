//! Embedded Linux DRM/KMS hardware overlay plane abstraction and UI hole-punching.

use astra_render::Rect;

use crate::raster::RgbaCanvas;

use super::{compute_fit_rects, VideoFit};

/// Hardware scanout pixel formats supported by embedded Linux DRM/KMS overlay planes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayFormat {
    /// Semi-planar YUV 4:2:0 (`DRM_FORMAT_NV12`).
    Nv12,
    /// Packed YUV 4:2:2 (`DRM_FORMAT_YUYV`).
    Yuyv,
    /// 32-bit RGB without alpha (`DRM_FORMAT_XRGB8888`).
    Xrgb8888,
}

impl OverlayFormat {
    /// Returns the 4-byte DRM FourCC identifier for this plane format.
    #[must_use]
    pub const fn fourcc(self) -> [u8; 4] {
        match self {
            Self::Nv12 => *b"NV12",
            Self::Yuyv => *b"YUYV",
            Self::Xrgb8888 => *b"XR24",
        }
    }
}

/// Integer rectangle in DRM/KMS plane or CRTC coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayPlaneRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl OverlayPlaneRect {
    #[must_use]
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// Atomic DRM/KMS overlay plane configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayPlaneConfig {
    pub plane_id: u32,
    pub format: OverlayFormat,
    pub src_rect: OverlayPlaneRect,
    pub dst_rect: OverlayPlaneRect,
    pub zpos: u32,
}

/// Errors returned by a [`DrmOverlayPlane`] implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrmOverlayError {
    /// Overlay plane does not support the requested pixel format.
    UnsupportedFormat(OverlayFormat),
    /// Source or destination plane rectangle has zero area.
    InvalidRect,
    /// DMA-BUF file descriptor or stride is invalid.
    InvalidBuffer,
    /// Atomic KMS commit failed.
    CommitFailed,
}

/// Abstraction over an embedded Linux DRM/KMS hardware overlay plane for zero-copy scanout.
pub trait DrmOverlayPlane {
    fn plane_id(&self) -> u32;
    fn supports_format(&self, format: OverlayFormat) -> bool;
    fn configure(&mut self, config: OverlayPlaneConfig) -> Result<(), DrmOverlayError>;
    fn set_dmabuf_fd(&mut self, fd: i32, stride: u32) -> Result<(), DrmOverlayError>;
    fn disable(&mut self) -> Result<(), DrmOverlayError>;
    fn commit(&mut self) -> Result<(), DrmOverlayError>;
}

/// In-memory mock DRM/KMS overlay plane for tests and desktop simulation.
#[derive(Debug, Clone)]
pub struct MockDrmOverlayPlane {
    plane_id: u32,
    supported: Vec<OverlayFormat>,
    pub config: Option<OverlayPlaneConfig>,
    pub dmabuf: Option<(i32, u32)>,
    pub enabled: bool,
    pub commit_count: u64,
}

impl MockDrmOverlayPlane {
    #[must_use]
    pub fn new(plane_id: u32, supported: Vec<OverlayFormat>) -> Self {
        Self {
            plane_id,
            supported,
            config: None,
            dmabuf: None,
            enabled: false,
            commit_count: 0,
        }
    }
}

impl DrmOverlayPlane for MockDrmOverlayPlane {
    fn plane_id(&self) -> u32 {
        self.plane_id
    }

    fn supports_format(&self, format: OverlayFormat) -> bool {
        self.supported.contains(&format)
    }

    fn configure(&mut self, config: OverlayPlaneConfig) -> Result<(), DrmOverlayError> {
        if !self.supports_format(config.format) {
            return Err(DrmOverlayError::UnsupportedFormat(config.format));
        }
        if config.src_rect.width == 0
            || config.src_rect.height == 0
            || config.dst_rect.width == 0
            || config.dst_rect.height == 0
        {
            return Err(DrmOverlayError::InvalidRect);
        }
        self.config = Some(config);
        self.enabled = true;
        Ok(())
    }

    fn set_dmabuf_fd(&mut self, fd: i32, stride: u32) -> Result<(), DrmOverlayError> {
        if fd < 0 || stride == 0 {
            return Err(DrmOverlayError::InvalidBuffer);
        }
        self.dmabuf = Some((fd, stride));
        Ok(())
    }

    fn disable(&mut self) -> Result<(), DrmOverlayError> {
        self.enabled = false;
        self.config = None;
        Ok(())
    }

    fn commit(&mut self) -> Result<(), DrmOverlayError> {
        self.commit_count += 1;
        Ok(())
    }
}

/// Clears `rect` in `canvas` to transparent `[0, 0, 0, 0]` so an underlay DRM plane shows through.
pub fn punch_overlay_hole(canvas: &mut RgbaCanvas, rect: OverlayPlaneRect) {
    let x0 = rect.x.max(0) as u32;
    let y0 = rect.y.max(0) as u32;
    let x1 = (rect.x.saturating_add(rect.width as i32)).max(0) as u32;
    let y1 = (rect.y.saturating_add(rect.height as i32)).max(0) as u32;
    let x1 = x1.min(canvas.width);
    let y1 = y1.min(canvas.height);

    for py in y0..y1 {
        for px in x0..x1 {
            let idx = ((py * canvas.width + px) * 4) as usize;
            canvas.pixels[idx..idx + 4].copy_from_slice(&[0, 0, 0, 0]);
        }
    }
}

/// Places a video on `plane` with aspect fitting, commits it, and punches the UI hole in `canvas`.
pub fn place_video_overlay<P: DrmOverlayPlane>(
    plane: &mut P,
    canvas: &mut RgbaCanvas,
    src_w: u32,
    src_h: u32,
    dst: Rect,
    fit: VideoFit,
    format: OverlayFormat,
) -> Result<OverlayPlaneRect, DrmOverlayError> {
    let (src_crop, fitted_dst) = compute_fit_rects(src_w, src_h, dst, fit);
    let src_rect = OverlayPlaneRect::new(
        src_crop.x.round() as i32,
        src_crop.y.round() as i32,
        src_crop.width.round().max(0.0) as u32,
        src_crop.height.round().max(0.0) as u32,
    );
    let dst_rect = OverlayPlaneRect::new(
        fitted_dst.x.round() as i32,
        fitted_dst.y.round() as i32,
        fitted_dst.width.round().max(0.0) as u32,
        fitted_dst.height.round().max(0.0) as u32,
    );
    plane.configure(OverlayPlaneConfig {
        plane_id: plane.plane_id(),
        format,
        src_rect,
        dst_rect,
        zpos: 0,
    })?;
    plane.commit()?;
    punch_overlay_hole(canvas, dst_rect);
    Ok(dst_rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drm_overlay_places_plane_and_punches_transparent_hole() {
        let mut canvas = RgbaCanvas::new(32, 24, [40, 50, 60, 255]);
        let mut plane = MockDrmOverlayPlane::new(7, vec![OverlayFormat::Nv12, OverlayFormat::Yuyv]);
        plane.set_dmabuf_fd(42, 1280).unwrap();

        let placed = place_video_overlay(
            &mut plane,
            &mut canvas,
            16,
            8,
            Rect::new(4.0, 4.0, 16.0, 16.0),
            VideoFit::Contain,
            OverlayFormat::Nv12,
        )
        .unwrap();

        assert_eq!(placed, OverlayPlaneRect::new(4, 8, 16, 8));
        assert!(plane.enabled);
        assert_eq!(plane.commit_count, 1);
        assert_eq!(plane.config.unwrap().format.fourcc(), *b"NV12");
        assert_eq!(canvas.pixel(4, 8), [0, 0, 0, 0]);
        assert_eq!(canvas.pixel(19, 15), [0, 0, 0, 0]);
        assert_eq!(canvas.pixel(4, 7), [40, 50, 60, 255]);
        assert_eq!(canvas.pixel(2, 10), [40, 50, 60, 255]);
    }
}
