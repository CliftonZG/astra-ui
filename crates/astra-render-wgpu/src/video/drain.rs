//! Drains [`astra_render::take_pending_video_frames`] into [`VideoTexturePool`].

use super::pool::{
    create_plane_texture, samp_binding, tex_binding, validate_plane, write_plane, GpuVideoSlot,
    VideoTexturePool,
};
use super::tracker::PoolAction;
use super::types::{VideoColorRange, VideoColorSpace, VideoPlaneFormat};
use astra_render::{PendingVideoFrame, VideoPlanes};

impl VideoTexturePool {
    /// Uploads a single-plane RGBA8 video frame, reusing GPU textures when dimensions match.
    #[allow(clippy::too_many_arguments)]
    pub fn upload_rgba8(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        surface_id: u64,
        width: u32,
        height: u32,
        rgba: &[u8],
        stride: u32,
    ) -> bool {
        let Some(min_row) = width.checked_mul(4) else {
            return false;
        };
        if !validate_plane(rgba, stride, min_row, height) {
            return false;
        }
        let (action, evicted) =
            self.tracker
                .plan_upload(surface_id, VideoPlaneFormat::Rgba8, width, height);
        self.apply_evictions(&evicted);

        let slot = match action {
            PoolAction::ReuseInPlace => self.active.get_mut(&surface_id).expect("active slot"),
            PoolAction::RecycleIdle(idx) => {
                let recycled = self.idle.remove(idx).expect("idle slot");
                self.park_replaced(surface_id);
                self.active.entry(surface_id).or_insert(recycled)
            }
            PoolAction::Allocate => {
                self.park_replaced(surface_id);
                let created = allocate_rgba_slot(device, &self.layouts, width, height);
                self.active.entry(surface_id).or_insert(created)
            }
        };

        write_plane(queue, &slot.planes[0], rgba, stride, width, height);
        true
    }

    /// Uploads a single [`PendingVideoFrame`] into this pool.
    ///
    /// Returns `true` if the frame was uploaded. `ExternalHandle` frames are ignored here
    /// because Tier 1 external GPU textures are registered via [`Self::register_external_texture`].
    pub fn upload_pending_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &PendingVideoFrame,
    ) -> bool {
        match &frame.planes {
            VideoPlanes::Nv12 {
                y,
                y_stride,
                uv,
                uv_stride,
            } => self.upload_nv12(
                device,
                queue,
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
                queue,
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
            VideoPlanes::Rgba8 { data, stride } => self.upload_rgba8(
                device,
                queue,
                frame.surface_id,
                frame.width,
                frame.height,
                data,
                *stride,
            ),
            VideoPlanes::Rgb565 { data, stride } => {
                let Some(rgba) = rgb565_to_rgba(data, frame.width, frame.height, *stride) else {
                    return false;
                };
                let rgba_stride = frame.width.saturating_mul(4);
                self.upload_rgba8(
                    device,
                    queue,
                    frame.surface_id,
                    frame.width,
                    frame.height,
                    &rgba,
                    rgba_stride,
                )
            }
            VideoPlanes::ExternalHandle { .. } => false,
        }
    }

    /// Drains [`astra_render::take_pending_video_frames`] and uploads each frame into this pool.
    pub fn drain_pending_frames(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> usize {
        let pending = astra_render::take_pending_video_frames();
        let mut uploaded = 0;
        for frame in &pending {
            if self.upload_pending_frame(device, queue, frame) {
                uploaded += 1;
            }
        }
        uploaded
    }
}

fn allocate_rgba_slot(
    device: &wgpu::Device,
    layouts: &super::pool::VideoBindGroupLayouts,
    width: u32,
    height: u32,
) -> GpuVideoSlot {
    let tex = create_plane_texture(
        device,
        "astra-video-rgba",
        width,
        height,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("astra-video-rgba-bg"),
        layout: &layouts.rgba,
        entries: &[tex_binding(0, &view), samp_binding(&layouts.sampler)],
    });
    GpuVideoSlot {
        format: VideoPlaneFormat::Rgba8,
        width,
        height,
        bind_group,
        planes: vec![tex],
        external_source: None,
        color_space: VideoColorSpace::Bt709,
        color_range: VideoColorRange::Full,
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
        for px in line.as_chunks::<2>().0 {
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
