//! Hardware-accelerated `wgpu` backend with SDF shapes, Swash R8 glyph atlas, and scissor clipping.

use astra_render::{DisplayList, Rect, RenderBackend};
use astra_text::{FontStyle, TextEngine, ATLAS_SIZE};
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

use crate::tessellator::{tessellate_display_list, DrawBatch};

/// Live GPU renderer targeting Metal (macOS), Vulkan (Linux/Android), DX12 (Windows), or WebGPU.
pub struct WgpuBackend {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    atlas_texture: wgpu::Texture,
    atlas_bind_group: wgpu::BindGroup,
    text_engine: TextEngine,
    scale_factor: f32,
    clear_color: wgpu::Color,
    pending_batches: Vec<DrawBatch>,
    pub last_quad_count: usize,
    pub frames_presented: u64,
}

impl WgpuBackend {
    /// Initializes a `wgpu` surface, device, queue, R8 glyph atlas, and unified SDF pipeline.
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let scale_factor = window.scale_factor().clamp(1.0, 4.0) as f32;
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("create_surface failed: {e}"))?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| "No compatible GPU adapter found".to_string())?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("astra-wgpu-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::default(),
            },
            None,
        ))
        .map_err(|e| format!("request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let atlas_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("astra-glyph-atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let atlas_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("astra-glyph-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("astra-atlas-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let atlas_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("astra-atlas-bg"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&atlas_sampler),
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("astra-ui-sdf-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("astra-ui-pipeline-layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("astra-ui-sdf-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[crate::tessellator::Vertex::desc()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        Ok(Self {
            surface,
            device,
            queue,
            config,
            pipeline,
            atlas_texture,
            atlas_bind_group,
            text_engine: TextEngine::new(),
            scale_factor,
            clear_color: wgpu::Color {
                r: 0.08,
                g: 0.09,
                b: 0.11,
                a: 1.0,
            },
            pending_batches: Vec::new(),
            last_quad_count: 0,
            frames_presented: 0,
        })
    }

    pub fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
        self.clear_color = wgpu::Color { r, g, b, a };
    }

    pub fn set_scale_factor(&mut self, scale_factor: f64) {
        self.scale_factor = scale_factor.clamp(1.0, 4.0) as f32;
    }

    /// Borrows the live [`TextEngine`] for shaped width measurement and atlas diagnostics.
    pub fn text_engine_mut(&mut self) -> &mut TextEngine {
        &mut self.text_engine
    }

    #[must_use]
    pub fn atlas_glyph_count(&self) -> usize {
        self.text_engine.atlas().glyph_count()
    }

    /// Submits a retained display list using logical window size and font style.
    pub fn submit_display_list_logical(
        &mut self,
        list: &DisplayList,
        logical_w: f32,
        logical_h: f32,
    ) {
        self.submit_display_list_styled(list, logical_w, logical_h, FontStyle::Sans);
    }

    /// Submits a retained display list with an explicit [`FontStyle`].
    pub fn submit_display_list_styled(
        &mut self,
        list: &DisplayList,
        logical_w: f32,
        logical_h: f32,
        style: FontStyle,
    ) {
        let batches = tessellate_display_list(
            list,
            logical_w,
            logical_h,
            self.scale_factor,
            &mut self.text_engine,
            style,
        );
        self.pending_batches.extend(batches);
    }

    fn upload_atlas_if_dirty(&mut self) {
        if !self.text_engine.atlas().is_dirty() {
            return;
        }
        let atlas = self.text_engine.atlas();
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            atlas.pixels(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas.width()),
                rows_per_image: Some(atlas.height()),
            },
            wgpu::Extent3d {
                width: atlas.width(),
                height: atlas.height(),
                depth_or_array_layers: 1,
            },
        );
        self.text_engine.atlas_mut().clear_dirty();
    }

    fn clamp_scissor(&self, clip: Rect) -> Option<(u32, u32, u32, u32)> {
        let max_w = self.config.width;
        let max_h = self.config.height;
        let x0 = (clip.x * self.scale_factor).floor().max(0.0) as u32;
        let y0 = (clip.y * self.scale_factor).floor().max(0.0) as u32;
        let x1 = ((clip.x + clip.width) * self.scale_factor).ceil().max(0.0) as u32;
        let y1 = ((clip.y + clip.height) * self.scale_factor).ceil().max(0.0) as u32;
        let x0 = x0.min(max_w);
        let y0 = y0.min(max_h);
        let w = x1.min(max_w).saturating_sub(x0);
        let h = y1.min(max_h).saturating_sub(y0);
        if w == 0 || h == 0 {
            None
        } else {
            Some((x0, y0, w, h))
        }
    }
}

impl RenderBackend for WgpuBackend {
    fn begin_frame(&mut self) {
        self.pending_batches.clear();
    }

    fn submit_display_list(&mut self, list: &DisplayList) {
        let lw = self.config.width as f32 / self.scale_factor;
        let lh = self.config.height as f32 / self.scale_factor;
        self.submit_display_list_logical(list, lw, lh);
    }

    fn present(&mut self) {
        self.upload_atlas_if_dirty();

        let frame = match self.surface.get_current_texture() {
            Ok(tex) => tex,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            Err(_) => return,
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut all_verts = Vec::new();
        let mut ranges: Vec<(Option<Rect>, u32, u32)> = Vec::with_capacity(self.pending_batches.len());
        for batch in &self.pending_batches {
            let start = all_verts.len() as u32;
            let count = batch.vertices.len() as u32;
            all_verts.extend_from_slice(&batch.vertices);
            ranges.push((batch.clip, start, count));
        }

        self.last_quad_count = all_verts.len() / 6;
        let vertex_buffer = if !all_verts.is_empty() {
            Some(self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("astra-ui-vertex-buffer"),
                contents: bytemuck::cast_slice(&all_verts),
                usage: wgpu::BufferUsages::VERTEX,
            }))
        } else {
            None
        };

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("astra-ui-encoder"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-ui-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.clear_color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.atlas_bind_group, &[]);
            if let Some(ref buf) = vertex_buffer {
                pass.set_vertex_buffer(0, buf.slice(..));
                for (clip, start, count) in ranges {
                    if count == 0 {
                        continue;
                    }
                    if let Some(rect) = clip {
                        let Some((sx, sy, sw, sh)) = self.clamp_scissor(rect) else {
                            continue;
                        };
                        pass.set_scissor_rect(sx, sy, sw, sh);
                    } else {
                        pass.set_scissor_rect(0, 0, self.config.width, self.config.height);
                    }
                    pass.draw(start..start + count, 0..1);
                }
            }
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        self.frames_presented += 1;
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
        }
    }

    fn on_device_loss(&mut self) {
        self.surface.configure(&self.device, &self.config);
    }
}
