//! Drains [`astra_render::take_pending_video_frames`] into [`MetalVideoTexturePool`].

use super::native::{
    alloc_plane, upload_region, valid_plane, MetalVideoSurface, MetalVideoTexturePool,
};
use super::{MetalVideoColorRange, MetalVideoColorSpace, MetalVideoPlaneFormat};
use astra_render::{PendingVideoFrame, VideoPlanes};
use metal::{Device, MTLPixelFormat};

impl MetalVideoTexturePool {
    /// Uploads a single-plane RGBA8 video frame, reusing the `MTLTexture` when dimensions match.
    #[allow(clippy::too_many_arguments)]
    pub fn upload_rgba8(
        &mut self,
        device: &Device,
        surface_id: u64,
        width: u32,
        height: u32,
        rgba: &[u8],
        stride: u32,
    ) -> bool {
        let Some(min_row) = width.checked_mul(4) else {
            return false;
        };
        if !valid_plane(rgba, stride, min_row, height) {
            return false;
        }
        let can_reuse = self.surfaces.get(&surface_id).is_some_and(|s| {
            !s.is_zero_copy
                && s.format == MetalVideoPlaneFormat::Rgba8
                && s.width == width
                && s.height == height
        });
        if can_reuse {
            self.reuses += 1;
        } else {
            self.allocations += 1;
            let tex = alloc_plane(device, width, height, MTLPixelFormat::RGBA8Unorm_sRGB);
            self.surfaces.insert(
                surface_id,
                MetalVideoSurface {
                    format: MetalVideoPlaneFormat::Rgba8,
                    width,
                    height,
                    planes: vec![tex],
                    is_zero_copy: false,
                    color_space: MetalVideoColorSpace::Bt709,
                    color_range: MetalVideoColorRange::Full,
                },
            );
        }
        let surf = self.surfaces.get(&surface_id).expect("surface present");
        upload_region(&surf.planes[0], width, height, rgba, stride);
        true
    }

    /// Uploads a single [`PendingVideoFrame`] into this Metal pool.
    pub fn upload_pending_frame(&mut self, device: &Device, frame: &PendingVideoFrame) -> bool {
        match &frame.planes {
            VideoPlanes::Nv12 {
                y,
                y_stride,
                uv,
                uv_stride,
            } => self.upload_nv12(
                device,
                frame.surface_id,
                frame.width,
                frame.height,
                y,
                *y_stride,
                uv,
                *uv_stride,
            ),
            VideoPlanes::I420 {
                y,
                y_stride,
                u,
                u_stride,
                v,
                v_stride,
            } => self.upload_i420(
                device,
                frame.surface_id,
                frame.width,
                frame.height,
                y,
                *y_stride,
                u,
                *u_stride,
                v,
                *v_stride,
            ),
            VideoPlanes::Rgba8 { data, stride } => {
                self.upload_rgba8(device, frame.surface_id, frame.width, frame.height, data, *stride)
            }
            VideoPlanes::Rgb565 { data, stride } => {
                let Some(rgba) = rgb565_to_rgba(data, frame.width, frame.height, *stride) else {
                    return false;
                };
                self.upload_rgba8(
                    device,
                    frame.surface_id,
                    frame.width,
                    frame.height,
                    &rgba,
                    frame.width.saturating_mul(4),
                )
            }
            VideoPlanes::ExternalHandle { .. } => false,
        }
    }

    /// Drains [`astra_render::take_pending_video_frames`] and uploads all CPU-backed frames.
    pub fn drain_pending_frames(&mut self, device: &Device) -> usize {
        let pending = astra_render::take_pending_video_frames();
        let mut uploaded = 0;
        for frame in &pending {
            if self.upload_pending_frame(device, frame) {
                uploaded += 1;
            }
        }
        uploaded
    }
}

fn rgb565_to_rgba(data: &[u8], width: u32, height: u32, stride: u32) -> Option<Vec<u8>> {
    let row_bytes = (width as usize).checked_mul(2)?;
    let stride = stride as usize;
    if stride < row_bytes || data.len() < stride.checked_mul(height as usize)? {
        return None;
    }
    let mut out = Vec::with_capacity((width as usize).checked_mul(height as usize)?.checked_mul(4)?);
    for row in 0..(height as usize) {
        let line = &data[row * stride..row * stride + row_bytes];
        for px in line.chunks_exact(2) {
            let v = u16::from_be_bytes([px[0], px[1]]);
            let r5 = ((v >> 11) & 0x1F) as u8;
            let g6 = ((v >> 5) & 0x3F) as u8;
            let b5 = (v & 0x1F) as u8;
            out.extend_from_slice(&[
                (r5 << 3) | (r5 >> 2),
                (g6 << 2) | (g6 >> 4),
                (b5 << 3) | (b5 >> 2),
                255,
            ]);
        }
    }
    Some(out)
}
