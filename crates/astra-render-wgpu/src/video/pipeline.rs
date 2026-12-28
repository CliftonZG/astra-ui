//! Rounded-corner planar YUV (`NV12`/`I420`) and external-texture GPU video render pipeline.

use super::pool::{VideoBindGroupLayouts, VideoTexturePool};
use super::types::{
    compute_video_uv_fit, VideoPlaneFormat, VideoQuadParams, VideoVertex, VIDEO_YUV_WGSL,
};
use astra_render::Rect;

/// Emits a 6-vertex rounded video quad in NDC space with aspect-fit UV mapping into `out`.
pub fn push_video_quad(out: &mut Vec<VideoVertex>, params: &VideoQuadParams) {
    let rect = params.rect;
    if rect.width <= 0.0
        || rect.height <= 0.0
        || params.surface_w <= 0.0
        || params.surface_h <= 0.0
    {
        return;
    }
    let (x0, x1) = (
        (rect.x / params.surface_w) * 2.0 - 1.0,
        ((rect.x + rect.width) / params.surface_w) * 2.0 - 1.0,
    );
    let (y0, y1) = (
        1.0 - (rect.y / params.surface_h) * 2.0,
        1.0 - ((rect.y + rect.height) / params.surface_h) * 2.0,
    );
    let uv = compute_video_uv_fit(
        rect.width,
        rect.height,
        params.video_w,
        params.video_h,
        params.fit,
    );
    let rect_half_size = [rect.width * 0.5, rect.height * 0.5];
    let packed = [
        params.radius.max(0.0),
        params.opacity.clamp(0.0, 1.0),
        params.color_space.shader_code(),
        params.color_range.shader_code(),
    ];
    let v = |px, py, lx, ly, vx, vy| VideoVertex {
        pos: [px, py],
        local_uv: [lx, ly],
        video_uv: [vx, vy],
        rect_half_size,
        params: packed,
    };
    out.extend_from_slice(&[
        v(x0, y0, 0.0, 0.0, uv.u0, uv.v0),
        v(x0, y1, 0.0, 1.0, uv.u0, uv.v1),
        v(x1, y0, 1.0, 0.0, uv.u1, uv.v0),
        v(x1, y0, 1.0, 0.0, uv.u1, uv.v0),
        v(x0, y1, 0.0, 1.0, uv.u0, uv.v1),
        v(x1, y1, 1.0, 1.0, uv.u1, uv.v1),
    ]);
}

/// Clip-grouped quad batch targeting a single pooled or external video surface.
#[derive(Debug, Clone)]
pub struct VideoDrawBatch {
    pub clip: Option<Rect>,
    pub surface_id: u64,
    pub vertices: Vec<VideoVertex>,
}

/// Compiled `wgpu` render pipelines for `NV12`, `I420`, and `RGBA/External` video surfaces.
pub struct VideoPipeline {
    nv12_pipeline: wgpu::RenderPipeline,
    i420_pipeline: wgpu::RenderPipeline,
    rgba_pipeline: wgpu::RenderPipeline,
    vbuf: wgpu::Buffer,
    vbuf_cap: u64,
}

impl VideoPipeline {
    /// Compiles the WGSL video shader and creates render pipelines for `NV12`, `I420`, and `RGBA`.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        layouts: &VideoBindGroupLayouts,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("astra-video-yuv-shader"),
            source: wgpu::ShaderSource::Wgsl(VIDEO_YUV_WGSL.into()),
        });

        let nv12_pipeline = create_format_pipeline(
            device,
            &shader,
            &layouts.nv12,
            "astra-video-nv12-pipeline",
            "fs_nv12",
            target_format,
        );
        let i420_pipeline = create_format_pipeline(
            device,
            &shader,
            &layouts.i420,
            "astra-video-i420-pipeline",
            "fs_i420",
            target_format,
        );
        let rgba_pipeline = create_format_pipeline(
            device,
            &shader,
            &layouts.rgba,
            "astra-video-rgba-pipeline",
            "fs_rgba",
            target_format,
        );

        let vbuf_cap = (std::mem::size_of::<VideoVertex>() * 64) as u64;
        let vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("astra-video-vbuf"),
            size: vbuf_cap,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            nv12_pipeline,
            i420_pipeline,
            rgba_pipeline,
            vbuf,
            vbuf_cap,
        }
    }

    /// Uploads all draw batches into the shared vertex buffer with one `queue.write_buffer` call.
    ///
    /// Returns `(batch_index, surface_id, byte_offset, vertex_count)` tuples ready for
    /// [`Self::draw_uploaded_batch`].
    pub fn upload_batches(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pool: &VideoTexturePool,
        batches: &[VideoDrawBatch],
    ) -> Vec<(usize, u64, u64, u32)> {
        let mut all_verts: Vec<VideoVertex> = Vec::new();
        let mut draws = Vec::with_capacity(batches.len());
        let stride = std::mem::size_of::<VideoVertex>() as u64;

        for (idx, batch) in batches.iter().enumerate() {
            if batch.vertices.is_empty() || pool.get_slot(batch.surface_id).is_none() {
                continue;
            }
            let offset = (all_verts.len() as u64) * stride;
            all_verts.extend_from_slice(&batch.vertices);
            draws.push((idx, batch.surface_id, offset, batch.vertices.len() as u32));
        }

        if all_verts.is_empty() {
            return draws;
        }
        let bytes = bytemuck::cast_slice(&all_verts);
        let needed = bytes.len() as u64;
        if needed > self.vbuf_cap {
            self.vbuf_cap = needed.next_power_of_two();
            self.vbuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("astra-video-vbuf"),
                size: self.vbuf_cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        queue.write_buffer(&self.vbuf, 0, bytes);
        draws
    }

    /// Draws one previously uploaded video batch inside an active `wgpu::RenderPass`.
    pub fn draw_uploaded_batch<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        pool: &'a VideoTexturePool,
        surface_id: u64,
        byte_offset: u64,
        vert_count: u32,
    ) {
        let Some(slot) = pool.get_slot(surface_id) else {
            return;
        };
        let pipeline = match slot.format {
            VideoPlaneFormat::Nv12 => &self.nv12_pipeline,
            VideoPlaneFormat::I420 => &self.i420_pipeline,
            VideoPlaneFormat::Rgba8 => &self.rgba_pipeline,
        };
        let end = byte_offset + (vert_count as u64) * (std::mem::size_of::<VideoVertex>() as u64);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &slot.bind_group, &[]);
        pass.set_vertex_buffer(0, self.vbuf.slice(byte_offset..end));
        pass.draw(0..vert_count, 0..1);
    }
}

fn create_format_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    bgl: &wgpu::BindGroupLayout,
    label: &str,
    fs_entry: &str,
    target_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[bgl],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: &[VideoVertex::desc()],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs_entry),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::{
        ExternalTextureSource, ExternalVideoTexture, VideoColorRange, VideoColorSpace, VideoFit,
        VideoPoolConfig,
    };

    #[test]
    fn wgsl_shader_declares_required_entry_points_and_color_matrices() {
        assert!(VIDEO_YUV_WGSL.contains("fn vs_main("));
        assert!(VIDEO_YUV_WGSL.contains("fn fs_nv12("));
        assert!(VIDEO_YUV_WGSL.contains("fn fs_i420("));
        assert!(VIDEO_YUV_WGSL.contains("fn fs_rgba("));
        assert!(VIDEO_YUV_WGSL.contains("sd_rounded_box"));
        assert!(VIDEO_YUV_WGSL.contains("1.5748")); // BT.709 Cr->R
        assert!(VIDEO_YUV_WGSL.contains("1.402")); // BT.601 Cr->R
    }

    #[test]
    fn push_video_quad_emits_ndc_and_fit_uvs() {
        let mut verts = Vec::new();
        push_video_quad(
            &mut verts,
            &VideoQuadParams {
                rect: Rect::new(0.0, 0.0, 200.0, 200.0),
                surface_w: 400.0,
                surface_h: 400.0,
                video_w: 1600,
                video_h: 900,
                radius: 10.0,
                fit: VideoFit::Cover,
                opacity: 0.75,
                color_space: VideoColorSpace::Bt601,
                color_range: VideoColorRange::Full,
            },
        );
        assert_eq!(verts.len(), 6);
        assert_eq!(verts[0].pos, [-1.0, 1.0]);
        assert_eq!(verts[5].pos, [0.0, 0.0]);
        assert!((verts[0].video_uv[0] - 0.21875).abs() < 1e-5);
        assert!((verts[5].video_uv[0] - 0.78125).abs() < 1e-5);
        assert_eq!(verts[0].params, [10.0, 0.75, 1.0, 1.0]);
    }

    #[test]
    fn headless_wgpu_pipeline_compiles_and_pool_recycles_textures() {
        let instance = wgpu::Instance::default();
        let Some(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
        })) else {
            // Headless CI without a GPU adapter skips hardware pipeline creation gracefully.
            return;
        };
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("video-test-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults(),
                memory_hints: wgpu::MemoryHints::default(),
            },
            None,
        )) else {
            return;
        };

        let mut pool = VideoTexturePool::new(
            &device,
            VideoPoolConfig {
                max_active_surfaces: 4,
                max_idle_slots: 2,
            },
        );
        let _pipeline = VideoPipeline::new(
            &device,
            wgpu::TextureFormat::Bgra8UnormSrgb,
            pool.layouts(),
        );

        let y = vec![128u8; 64 * 32];
        let uv = vec![128u8; 64 * 16];
        assert!(pool.upload_nv12(&device, &queue, 1, 64, 32, &y, 64, &uv, 64));
        assert!(pool.upload_nv12(&device, &queue, 1, 64, 32, &y, 64, &uv, 64));
        assert_eq!(pool.stats().allocations, 1);
        assert_eq!(pool.stats().in_place_reuses, 1);

        let u = vec![128u8; 32 * 16];
        let v = vec![128u8; 32 * 16];
        assert!(pool.upload_i420(&device, &queue, 2, 64, 32, &y, 64, &u, 32, &v, 32));
        assert_eq!(pool.surface_info(2), Some((64, 32, VideoPlaneFormat::I420)));

        // Tier 1 external GPU texture registration hook.
        let ext_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test-external-video"),
            size: wgpu::Extent3d {
                width: 32,
                height: 32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        pool.register_external_texture(
            &device,
            99,
            ExternalVideoTexture::from_rgba_texture(
                ext_tex,
                32,
                32,
                ExternalTextureSource::IoSurface,
            ),
        );
        assert!(pool.is_external(99));
        assert!(pool.release_surface(99));
        assert!(!pool.is_external(99));
    }
}
