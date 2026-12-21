//! Retained multi-layer `wgpu` backend with offscreen backdrop caching, partial-damage
//! scissor passes, grow-only GPU vertex buffers, Swash R8 glyph atlas, and SDF shapes.

use astra_render::{DisplayList, EffectQuality, Rect, RenderBackend};
use astra_text::{FontStyle, TextEngine, ATLAS_SIZE};
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

use crate::glass::{GlassBatch, GlassPassTargets, GlassPipeline};
use crate::gpu_cache::{GpuFrameStats, LayerSurfaceCache, ReusableVertexBuffer};
use crate::gpu_context::GpuContext;
use crate::image_pipeline::{ImageDrawBatch, ImagePipeline};
use crate::node_cache::{tessellate_epoch_safe, BackdropNodeCache, NodeUpdateCtx};
use crate::tessellator::{
    srgb_to_linear, tessellate_display_list_with_effects, DrawBatch, Vertex,
};

/// Live GPU renderer targeting Metal (macOS), Vulkan (Linux/Android), DX12 (Windows), or WebGPU.
pub struct WgpuBackend {
    surface: wgpu::Surface<'static>,
    gpu: Arc<GpuContext>,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    blit_pipeline: wgpu::RenderPipeline,
    atlas_texture: wgpu::Texture,
    atlas_bind_group: wgpu::BindGroup,
    layer_bgl: wgpu::BindGroupLayout,
    layer_sampler: wgpu::Sampler,
    layers: LayerSurfaceCache,
    glass: GlassPipeline,
    image_pipeline: ImagePipeline,
    effect_quality: EffectQuality,
    backdrop_vbuf: ReusableVertexBuffer,
    overlay_pre_vbuf: ReusableVertexBuffer,
    overlay_vbuf: ReusableVertexBuffer,
    blit_vbuf: wgpu::Buffer,
    text_engine: TextEngine,
    scale_factor: f32,
    clear_color: wgpu::Color,
    backdrop_batches: Vec<DrawBatch>,
    backdrop_cache: BackdropNodeCache,
    overlay_pre_batches: Vec<DrawBatch>,
    overlay_batches: Vec<DrawBatch>,
    overlay_glass_batches: Vec<GlassBatch>,
    overlay_image_batches: Vec<ImageDrawBatch>,
    pub stats: GpuFrameStats,
    pub last_quad_count: usize,
    pub frames_presented: u64,
}

impl WgpuBackend {
    /// Initializes a `wgpu` surface, device, retained offscreen layers, and SDF pipeline.
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|e| format!("create_surface failed: {e}"))?;
        let gpu = GpuContext::new_for_surface(instance, &surface)?;
        Self::new_with_surface(window, surface, gpu)
    }

    /// Initializes a `WgpuBackend` reusing an existing shared [`GpuContext`].
    pub fn new_with_context(window: Arc<Window>, gpu: Arc<GpuContext>) -> Result<Self, String> {
        let surface = gpu
            .instance
            .create_surface(Arc::clone(&window))
            .map_err(|e| format!("create_surface failed: {e}"))?;
        Self::new_with_surface(window, surface, gpu)
    }

    /// Returns a cloned handle to the shared [`GpuContext`].
    #[must_use]
    pub fn gpu_context(&self) -> Arc<GpuContext> {
        Arc::clone(&self.gpu)
    }

    fn new_with_surface(
        window: Arc<Window>,
        surface: wgpu::Surface<'static>,
        gpu: Arc<GpuContext>,
    ) -> Result<Self, String> {
        let size = window.inner_size();
        let scale_factor = window.scale_factor().clamp(1.0, 4.0) as f32;
        let device = &gpu.device;
        let config = gpu.configure_surface(&surface, size.width, size.height);

        let tex_bgl = |label| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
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
            })
        };

        let atlas_bgl = tex_bgl("astra-atlas-bgl");
        let layer_bgl = tex_bgl("astra-layer-bgl");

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
        let atlas_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("astra-atlas-bg"),
            layout: &atlas_bgl,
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

        let layer_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("astra-layer-sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..wgpu::SamplerDescriptor::default()
        });
        let layers = LayerSurfaceCache::new(
            device,
            &layer_bgl,
            &layer_sampler,
            config.width,
            config.height,
            config.format,
        );
        let glass = GlassPipeline::new(device, config.format, config.width, config.height);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("astra-ui-sdf-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let ui_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("astra-ui-pipeline-layout"),
            bind_group_layouts: &[&atlas_bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("astra-ui-sdf-pipeline"),
            layout: Some(&ui_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Vertex::desc()],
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
                cull_mode: None,
                ..wgpu::PrimitiveState::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let blit_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("astra-blit-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("blit.wgsl").into()),
        });
        let blit_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("astra-blit-pipeline-layout"),
            bind_group_layouts: &[&layer_bgl],
            push_constant_ranges: &[],
        });
        let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("astra-blit-pipeline"),
            layout: Some(&blit_layout),
            vertex: wgpu::VertexState {
                module: &blit_shader,
                entry_point: Some("vs_main"),
                buffers: &[Vertex::desc()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &blit_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..wgpu::PrimitiveState::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let blit_verts = fullscreen_blit_vertices();
        let blit_vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("astra-blit-vbuf"),
            contents: bytemuck::cast_slice(&blit_verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let image_pipeline = ImagePipeline::new(device, config.format);
        let backdrop_vbuf = ReusableVertexBuffer::new(device, "astra-backdrop-vbuf", 4096);
        let overlay_pre_vbuf = ReusableVertexBuffer::new(device, "astra-overlay-pre-vbuf", 128);
        let overlay_vbuf = ReusableVertexBuffer::new(device, "astra-overlay-vbuf", 256);

        Ok(Self {
            surface,
            gpu,
            config,
            pipeline,
            blit_pipeline,
            atlas_texture,
            atlas_bind_group,
            layer_bgl,
            layer_sampler,
            layers,
            glass,
            image_pipeline,
            effect_quality: EffectQuality::Ultra,
            backdrop_vbuf,
            overlay_pre_vbuf,
            overlay_vbuf,
            blit_vbuf,
            text_engine: TextEngine::new(),
            scale_factor,
            clear_color: wgpu::Color {
                r: f64::from(srgb_to_linear(0.067)),
                g: f64::from(srgb_to_linear(0.075)),
                b: f64::from(srgb_to_linear(0.094)),
                a: 1.0,
            },
            backdrop_batches: Vec::new(),
            backdrop_cache: BackdropNodeCache::new(),
            overlay_pre_batches: Vec::new(),
            overlay_batches: Vec::new(),
            overlay_glass_batches: Vec::new(),
            overlay_image_batches: Vec::new(),
            stats: GpuFrameStats {
                last_path: "init",
                ..GpuFrameStats::default()
            },
            last_quad_count: 0,
            frames_presented: 0,
        })
    }

    /// Sets the clear color from sRGB `[0.0, 1.0]` components, converting RGB to linear
    /// so `*Srgb` swapchains match exact dark and light hex values without washout.
    pub fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
        self.clear_color = wgpu::Color {
            r: f64::from(srgb_to_linear(r as f32)),
            g: f64::from(srgb_to_linear(g as f32)),
            b: f64::from(srgb_to_linear(b as f32)),
            a,
        };
    }

    /// Uploads or replaces a cached RGBA8 sRGB image texture on the GPU.
    pub fn upload_image(&mut self, id: u64, width: u32, height: u32, rgba: &[u8]) {
        self.image_pipeline
            .upload_rgba(&self.gpu.device, &self.gpu.queue, id, width, height, rgba);
    }

    /// Recycles `old_id`'s GPU texture/bind-group slot for `new_id` when dimensions match
    /// (zero allocation churn during LRU scrolling).
    pub fn recycle_image(&mut self, old_id: u64, new_id: u64, width: u32, height: u32, rgba: &[u8]) {
        self.image_pipeline
            .recycle_rgba(&self.gpu, old_id, new_id, width, height, rgba);
    }

    /// Removes a cached GPU image texture by `id`.
    pub fn remove_image(&mut self, id: u64) -> bool {
        self.image_pipeline.remove(id)
    }

    pub fn set_scale_factor(&mut self, scale_factor: f64) {
        self.scale_factor = scale_factor.clamp(1.0, 4.0) as f32;
    }

    #[must_use]
    pub fn atlas_glyph_count(&self) -> usize {
        self.text_engine.atlas().glyph_count()
    }

    #[must_use]
    pub fn atlas_epoch(&self) -> u64 {
        self.text_engine.atlas_epoch()
    }

    /// Mutably borrows the internal [`TextEngine`] for shaped paragraph layout and measurements.
    pub fn text_engine_mut(&mut self) -> &mut TextEngine {
        &mut self.text_engine
    }

    /// Updates the global backdrop effect quality tier (Opaque / Lightweight / Balanced / Ultra).
    pub fn set_effect_quality(&mut self, quality: EffectQuality) {
        self.effect_quality = quality;
    }

    #[must_use]
    pub fn effect_quality(&self) -> EffectQuality {
        self.effect_quality
    }

    pub fn begin_backdrop(&mut self) {
        self.backdrop_batches.clear();
    }

    /// Re-tessellates and caches vertex batches for a single backdrop node ID.
    pub fn update_backdrop_node(
        &mut self,
        node_id: u64,
        list: &DisplayList,
        logical_w: f32,
        logical_h: f32,
        style: FontStyle,
    ) {
        self.backdrop_cache.update_node(
            node_id,
            list,
            NodeUpdateCtx {
                logical_w,
                logical_h,
                scale_factor: self.scale_factor,
                style,
                effect_quality: self.effect_quality,
            },
            &mut self.text_engine,
        );
    }

    /// Flattens all cached per-node backdrop batches into the next frame, automatically
    /// re-tessellating any clean nodes whose glyph UVs were invalidated by an atlas recycle.
    pub fn submit_cached_backdrop(&mut self) {
        self.backdrop_batches = self.backdrop_cache.collect_fresh_batches(
            self.scale_factor,
            &mut self.text_engine,
            self.effect_quality,
        );
    }

    pub fn begin_overlay(&mut self) {
        self.overlay_pre_batches.clear();
        self.overlay_batches.clear();
        self.overlay_glass_batches.clear();
        self.overlay_image_batches.clear();
    }

    pub fn submit_backdrop_styled(
        &mut self,
        list: &DisplayList,
        logical_w: f32,
        logical_h: f32,
        style: FontStyle,
    ) {
        let (batches, _) = tessellate_epoch_safe(
            list,
            logical_w,
            logical_h,
            self.scale_factor,
            &mut self.text_engine,
            style,
            self.effect_quality,
        );
        self.backdrop_batches.extend(batches);
    }

    pub fn submit_overlay_styled(
        &mut self,
        list: &DisplayList,
        logical_w: f32,
        logical_h: f32,
        style: FontStyle,
    ) {
        let before = self.text_engine.atlas_epoch();
        let mut layer = tessellate_display_list_with_effects(
            list,
            logical_w,
            logical_h,
            self.scale_factor,
            &mut self.text_engine,
            style,
            self.effect_quality,
        );
        if self.text_engine.atlas_epoch() != before {
            layer = tessellate_display_list_with_effects(
                list,
                logical_w,
                logical_h,
                self.scale_factor,
                &mut self.text_engine,
                style,
                self.effect_quality,
            );
        }
        self.overlay_pre_batches.extend(layer.pre_glass);
        self.overlay_glass_batches.extend(layer.glass);
        self.overlay_image_batches.extend(layer.images);
        self.overlay_batches.extend(layer.post_glass);
    }

    /// Backwards-compatible helper submitting directly into the backdrop layer.
    pub fn submit_display_list_logical(&mut self, list: &DisplayList, logical_w: f32, logical_h: f32) {
        self.submit_backdrop_styled(list, logical_w, logical_h, FontStyle::Sans);
    }

    /// Full frame path: rebuilds `backdrop_tex`, copies to `composed_tex`, renders overlay, presents.
    pub fn present_full_backdrop(&mut self) {
        self.upload_atlas_if_dirty();
        let (bd_verts, bd_ranges) = flatten_batches(&self.backdrop_batches);
        let (pre_verts, pre_ranges) = flatten_batches(&self.overlay_pre_batches);
        let (ov_verts, ov_ranges) = flatten_batches(&self.overlay_batches);
        self.backdrop_vbuf.upload(&self.gpu.device, &self.gpu.queue, &bd_verts);
        self.overlay_pre_vbuf.upload(&self.gpu.device, &self.gpu.queue, &pre_verts);
        self.overlay_vbuf.upload(&self.gpu.device, &self.gpu.queue, &ov_verts);
        self.last_quad_count = (bd_verts.len() + pre_verts.len() + ov_verts.len()) / 6;

        let frame = match self.surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.gpu.device, &self.config);
                return;
            }
            Err(_) => return,
        };
        let swap_view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("astra-full-encoder"),
        });

        // 1. Render backdrop into retained offscreen texture.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-backdrop-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.layers.backdrop_view,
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
            self.draw_ranges(&mut pass, self.backdrop_vbuf.buffer(), &bd_ranges);
        }

        // 2. Copy retained backdrop -> composed layer & mark cached glass blur pyramid dirty.
        self.glass.mark_blur_dirty();
        encoder.copy_texture_to_texture(
            self.layers.backdrop_tex.as_image_copy(),
            self.layers.composed_tex.as_image_copy(),
            wgpu::Extent3d {
                width: self.layers.width,
                height: self.layers.height,
                depth_or_array_layers: 1,
            },
        );

        // 3. Draw pre-glass overlay UI (e.g., soft shadows underneath glass cards).
        if !pre_verts.is_empty() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-overlay-pre-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.layers.composed_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.draw_ranges(&mut pass, self.overlay_pre_vbuf.buffer(), &pre_ranges);
        }

        // 4. Draw frosted / Liquid Glass backdrop surfaces (rebuilding Kawase pyramid only if needed).
        if !self.overlay_glass_batches.is_empty() {
            self.glass.rebuild_blur_if_needed(
                &self.gpu.device,
                &self.gpu.queue,
                &mut encoder,
                &self.layers.backdrop_view,
                self.layers.width,
                self.layers.height,
            );
            let full_scissor = [(None, 0, 0, self.config.width, self.config.height)];
            self.glass.draw_glass_pass(
                &self.gpu,
                &mut encoder,
                GlassPassTargets {
                    backdrop_view: &self.layers.backdrop_view,
                    target_view: &self.layers.composed_view,
                },
                &self.overlay_glass_batches,
                &full_scissor,
            );
        }

        // 4. Draw overlay UI text/controls on top of composed layer (LoadOp::Load).
        if !ov_verts.is_empty() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-overlay-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.layers.composed_view,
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
            self.draw_ranges(&mut pass, self.overlay_vbuf.buffer(), &ov_ranges);
        }
        if !self.overlay_image_batches.is_empty() {
            let draws = self.image_pipeline.upload_batches(
                &self.gpu.device,
                &self.gpu.queue,
                &self.overlay_image_batches,
            );
            if !draws.is_empty() {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("astra-overlay-image-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.layers.composed_view,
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
                for (batch_idx, tex_id, byte_offset, vert_count) in draws {
                    if let Some(clip) = self.overlay_image_batches[batch_idx].clip {
                        let Some((sx, sy, sw, sh)) = self.clamp_scissor(clip) else {
                            continue;
                        };
                        pass.set_scissor_rect(sx, sy, sw, sh);
                    } else {
                        pass.set_scissor_rect(0, 0, self.config.width, self.config.height);
                    }
                    self.image_pipeline.draw_uploaded_batch(
                        &mut pass,
                        tex_id,
                        byte_offset,
                        vert_count,
                    );
                }
            }
        }

        // 4. Present composed texture to swapchain.
        self.blit_composed_to_swapchain(&mut encoder, &swap_view);
        self.gpu.queue.submit(std::iter::once(encoder.finish()));
        frame.present();

        let total_px = (self.layers.width as u64) * (self.layers.height as u64);
        self.frames_presented += 1;
        self.stats.last_path = "full_backdrop";
        self.stats.full_backdrop_renders += 1;
        self.stats.overlay_vertices = ov_verts.len();
        self.stats.damage_pixels = total_px;
        self.stats.total_pixels = total_px;
    }

    /// Partial-damage fast path (e.g., blinking caret): ZERO backdrop work, sub-rect DMA restore,
    /// and hardware scissored overlay draw directly into the cached `composed_tex`.
    pub fn present_overlay_partial(&mut self, damage_rects: &[Rect]) {
        let mut damage_px: u64 = 0;
        let physical_rects: Vec<(u32, u32, u32, u32)> = damage_rects
            .iter()
            .filter_map(|r| self.clamp_scissor(*r))
            .collect();
        if physical_rects.is_empty() {
            return;
        }

        self.upload_atlas_if_dirty();
        let (pre_verts, pre_ranges) = flatten_batches(&self.overlay_pre_batches);
        let (ov_verts, ov_ranges) = flatten_batches(&self.overlay_batches);
        self.overlay_pre_vbuf.upload(&self.gpu.device, &self.gpu.queue, &pre_verts);
        self.overlay_vbuf.upload(&self.gpu.device, &self.gpu.queue, &ov_verts);
        self.last_quad_count = (pre_verts.len() + ov_verts.len()) / 6;

        let frame = match self.surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.gpu.device, &self.config);
                return;
            }
            Err(_) => return,
        };
        let swap_view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("astra-partial-encoder"),
        });

        // 1. Restore exact backdrop pixels ONLY inside damaged sub-rects.
        for &(sx, sy, sw, sh) in &physical_rects {
            damage_px += (sw as u64) * (sh as u64);
            let mut src = self.layers.backdrop_tex.as_image_copy();
            src.origin = wgpu::Origin3d { x: sx, y: sy, z: 0 };
            let mut dst = self.layers.composed_tex.as_image_copy();
            dst.origin = wgpu::Origin3d { x: sx, y: sy, z: 0 };
            encoder.copy_texture_to_texture(
                src,
                dst,
                wgpu::Extent3d {
                    width: sw,
                    height: sh,
                    depth_or_array_layers: 1,
                },
            );
        }

        // 2a. Draw pre-glass overlay UI (shadows underneath glass), strictly scissored.
        if !pre_verts.is_empty() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-partial-overlay-pre-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.layers.composed_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.atlas_bind_group, &[]);
            pass.set_vertex_buffer(0, self.overlay_pre_vbuf.buffer().slice(..));
            for &dmg in damage_rects {
                for &(batch_clip, start, count) in &pre_ranges {
                    if count == 0 { continue; }
                    let effective = match batch_clip {
                        Some(clip) => match dmg.intersect(clip) { Some(r) => r, None => continue },
                        None => dmg,
                    };
                    if let Some((sx, sy, sw, sh)) = self.clamp_scissor(effective) {
                        pass.set_scissor_rect(sx, sy, sw, sh);
                        pass.draw(start..start + count, 0..1);
                    }
                }
            }
        }

        // 2b. Draw any frosted / Liquid Glass overlay quads (0 blur passes when backdrop cache is valid).
        if !self.overlay_glass_batches.is_empty() {
            self.glass.rebuild_blur_if_needed(
                &self.gpu.device,
                &self.gpu.queue,
                &mut encoder,
                &self.layers.backdrop_view,
                self.layers.width,
                self.layers.height,
            );
            let glass_scissors: Vec<(Option<Rect>, u32, u32, u32, u32)> = physical_rects
                .iter()
                .map(|&(sx, sy, sw, sh)| (None, sx, sy, sw, sh))
                .collect();
            self.glass.draw_glass_pass(
                &self.gpu,
                &mut encoder,
                GlassPassTargets {
                    backdrop_view: &self.layers.backdrop_view,
                    target_view: &self.layers.composed_view,
                },
                &self.overlay_glass_batches,
                &glass_scissors,
            );
        }

        // 3. Redraw ONLY overlay vertices, scissored strictly to (damage_rect ∩ batch_clip).
        if !ov_verts.is_empty() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-partial-overlay-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.layers.composed_view,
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
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.atlas_bind_group, &[]);
            pass.set_vertex_buffer(0, self.overlay_vbuf.buffer().slice(..));
            for &dmg in damage_rects {
                for &(batch_clip, start, count) in &ov_ranges {
                    if count == 0 {
                        continue;
                    }
                    let effective = match batch_clip {
                        Some(clip) => match dmg.intersect(clip) {
                            Some(r) => r,
                            None => continue,
                        },
                        None => dmg,
                    };
                    let Some((sx, sy, sw, sh)) = self.clamp_scissor(effective) else {
                        continue;
                    };
                    pass.set_scissor_rect(sx, sy, sw, sh);
                    pass.draw(start..start + count, 0..1);
                }
            }
        }

        // 3. Present cached composed texture to swapchain (single 6-vertex blit).
        self.blit_composed_to_swapchain(&mut encoder, &swap_view);
        self.gpu.queue.submit(std::iter::once(encoder.finish()));
        frame.present();

        let total_px = (self.layers.width as u64) * (self.layers.height as u64);
        self.frames_presented += 1;
        self.stats.last_path = "overlay_partial";
        self.stats.backdrop_cache_hits += 1;
        self.stats.overlay_vertices = ov_verts.len();
        self.stats.damage_pixels = damage_px;
        self.stats.total_pixels = total_px;
    }

    fn draw_ranges<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        buf: &'a wgpu::Buffer,
        ranges: &[(Option<Rect>, u32, u32)],
    ) {
        if ranges.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.atlas_bind_group, &[]);
        pass.set_vertex_buffer(0, buf.slice(..));
        for &(clip, start, count) in ranges {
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

    fn blit_composed_to_swapchain(&self, encoder: &mut wgpu::CommandEncoder, swap_view: &wgpu::TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("astra-swapchain-blit"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: swap_view,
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
        pass.set_pipeline(&self.blit_pipeline);
        pass.set_bind_group(0, &self.layers.composed_bind_group, &[]);
        pass.set_scissor_rect(0, 0, self.config.width, self.config.height);
        pass.set_vertex_buffer(0, self.blit_vbuf.slice(..));
        pass.draw(0..6, 0..1);
    }

    fn upload_atlas_if_dirty(&mut self) {
        if !self.text_engine.atlas().is_dirty() {
            return;
        }
        let atlas = self.text_engine.atlas();
        self.gpu.queue.write_texture(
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
        self.begin_backdrop();
        self.begin_overlay();
    }

    fn submit_display_list(&mut self, list: &DisplayList) {
        let lw = self.config.width as f32 / self.scale_factor;
        let lh = self.config.height as f32 / self.scale_factor;
        self.submit_backdrop_styled(list, lw, lh, FontStyle::Sans);
    }

    fn present(&mut self) {
        self.present_full_backdrop();
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.gpu.device, &self.config);
            self.layers = LayerSurfaceCache::new(
                &self.gpu.device,
                &self.layer_bgl,
                &self.layer_sampler,
                width,
                height,
                self.config.format,
            );
            self.glass.resize(&self.gpu.device, self.config.format, width, height);
        }
    }

    fn on_device_loss(&mut self) {
        self.surface.configure(&self.gpu.device, &self.config);
    }
}

type ClipRange = (Option<Rect>, u32, u32);

fn flatten_batches(batches: &[DrawBatch]) -> (Vec<Vertex>, Vec<ClipRange>) {
    let mut verts = Vec::new();
    let mut ranges = Vec::with_capacity(batches.len());
    for batch in batches {
        let start = verts.len() as u32;
        let count = batch.vertices.len() as u32;
        verts.extend_from_slice(&batch.vertices);
        ranges.push((batch.clip, start, count));
    }
    (verts, ranges)
}

fn fullscreen_blit_vertices() -> [Vertex; 6] {
    let c = [1.0, 1.0, 1.0, 1.0];
    let half = [1.0, 1.0];
    let p = [0.0, 0.0, 4.0, 0.0];
    [
        Vertex { pos: [-1.0, 1.0], color: c, uv: [0.0, 0.0], rect_half_size: half, params: p },
        Vertex { pos: [-1.0, -1.0], color: c, uv: [0.0, 1.0], rect_half_size: half, params: p },
        Vertex { pos: [1.0, 1.0], color: c, uv: [1.0, 0.0], rect_half_size: half, params: p },
        Vertex { pos: [1.0, 1.0], color: c, uv: [1.0, 0.0], rect_half_size: half, params: p },
        Vertex { pos: [-1.0, -1.0], color: c, uv: [0.0, 1.0], rect_half_size: half, params: p },
        Vertex { pos: [1.0, -1.0], color: c, uv: [1.0, 1.0], rect_half_size: half, params: p },
    ]
}
