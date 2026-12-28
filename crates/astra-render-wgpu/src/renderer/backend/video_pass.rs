//! Video surface upload draining and render-pass encoding for [`WgpuBackend`].

use super::WgpuBackend;
use crate::video::{
    push_video_quad, VideoColorRange, VideoColorSpace, VideoDrawBatch, VideoFit, VideoPipeline,
    VideoPoolConfig, VideoQuadParams, VideoTexturePool,
};
use astra_render::{Rect, VideoFit as RenderVideoFit};

/// Tessellated [`astra_render::DrawCommand::VideoSurface`] awaiting resolution against [`VideoTexturePool`].
#[derive(Debug, Clone, Copy)]
pub struct VideoDrawCmd {
    pub clip: Option<Rect>,
    pub rect: Rect,
    pub radius: f32,
    pub surface_id: u64,
    pub fit: RenderVideoFit,
    pub opacity: f32,
    pub surface_w: f32,
    pub surface_h: f32,
}

fn map_video_fit(fit: RenderVideoFit) -> VideoFit {
    match fit {
        RenderVideoFit::Contain => VideoFit::Contain,
        RenderVideoFit::Cover => VideoFit::Cover,
        RenderVideoFit::Fill => VideoFit::Fill,
    }
}

impl WgpuBackend {
    /// Borrows the GPU [`VideoTexturePool`] if video playback has been initialized.
    #[must_use]
    pub fn video_pool(&self) -> Option<&VideoTexturePool> {
        self.video_pool.as_ref()
    }

    /// Lazily initializes and mutably borrows the GPU [`VideoTexturePool`] (e.g. for Tier 1
    /// external texture registration).
    pub fn video_pool_mut(&mut self) -> &mut VideoTexturePool {
        let gpu = &self.gpu;
        self.video_pool
            .get_or_insert_with(|| VideoTexturePool::new(&gpu.device, VideoPoolConfig::default()))
    }

    /// Drains [`astra_render::take_pending_video_frames`] into [`VideoTexturePool`].
    ///
    /// Zero-alloc and lazy when no video frames are pending.
    pub(super) fn drain_pending_video_frames(&mut self) {
        let pending = astra_render::take_pending_video_frames();
        if pending.is_empty() {
            return;
        }
        let gpu = &self.gpu;
        let pool = self
            .video_pool
            .get_or_insert_with(|| VideoTexturePool::new(&gpu.device, VideoPoolConfig::default()));
        for frame in &pending {
            pool.upload_pending_frame(&gpu.device, &gpu.queue, frame);
        }
    }

    /// Encodes all queued [`VideoDrawCmd`] surfaces into `target_view` using [`VideoPipeline`].
    pub(super) fn render_overlay_videos(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        target_size: (u32, u32),
    ) {
        if self.overlay_video_cmds.is_empty() {
            return;
        }
        let Some(pool) = self.video_pool.as_ref() else {
            return;
        };

        let mut batches: Vec<VideoDrawBatch> = Vec::with_capacity(self.overlay_video_cmds.len());
        for cmd in &self.overlay_video_cmds {
            let Some((video_w, video_h, _)) = pool.surface_info(cmd.surface_id) else {
                continue;
            };
            let (color_space, color_range) = pool
                .surface_color(cmd.surface_id)
                .unwrap_or((VideoColorSpace::Bt709, VideoColorRange::Limited));
            let mut vertices = Vec::with_capacity(6);
            push_video_quad(
                &mut vertices,
                &VideoQuadParams {
                    rect: cmd.rect,
                    surface_w: cmd.surface_w,
                    surface_h: cmd.surface_h,
                    video_w,
                    video_h,
                    radius: cmd.radius,
                    opacity: cmd.opacity,
                    fit: map_video_fit(cmd.fit),
                    color_space,
                    color_range,
                },
            );
            if !vertices.is_empty() {
                batches.push(VideoDrawBatch {
                    clip: cmd.clip,
                    surface_id: cmd.surface_id,
                    vertices,
                });
            }
        }
        if batches.is_empty() {
            return;
        }

        let format = self.config.format;
        let gpu = &self.gpu;
        let draws = {
            let pipe = self
                .video_pipeline
                .get_or_insert_with(|| VideoPipeline::new(&gpu.device, format, pool.layouts()));
            pipe.upload_batches(&gpu.device, &gpu.queue, pool, &batches)
        };
        if draws.is_empty() {
            return;
        }
        let (Some(pipe), Some(pool)) = (self.video_pipeline.as_ref(), self.video_pool.as_ref()) else {
            return;
        };

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("astra-overlay-video-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_viewport(0.0, 0.0, target_size.0 as f32, target_size.1 as f32, 0.0, 1.0);
        for (batch_idx, surface_id, byte_offset, vert_count) in draws {
            if let Some(clip) = batches[batch_idx].clip {
                let Some((sx, sy, sw, sh)) = self.clamp_scissor_to(clip, target_size) else {
                    continue;
                };
                pass.set_scissor_rect(sx, sy, sw, sh);
            } else {
                pass.set_scissor_rect(0, 0, target_size.0, target_size.1);
            }
            pipe.draw_uploaded_batch(&mut pass, pool, surface_id, byte_offset, vert_count);
        }
    }
}
