//! Surface, pipeline, atlas, and offscreen-layer initialization for [`WgpuBackend`].

use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

use super::WgpuBackend;
use crate::gpu_cache::{GpuFrameStats, ReusableVertexBuffer};
use crate::gpu_context::GpuContext;
use crate::node_cache::BackdropNodeCache;
use crate::tessellator::{srgb_to_linear, Vertex};
use astra_render::EffectQuality;
use astra_text::{TextEngine, ATLAS_SIZE};

impl WgpuBackend {
    pub(super) fn new_with_surface(
        window: Arc<Window>,
        surface: wgpu::Surface<'static>,
        gpu: Arc<GpuContext>,
        text_engine: TextEngine,
    ) -> Result<Self, String> {
        let size = window.inner_size();
        let scale_factor = astra_render::PixelScale::new(window.scale_factor() as f32, 1.).factor();
        let device = &gpu.device;
        let config = gpu.configure_surface(&surface, size.width, size.height);
        let target_format = config
            .view_formats
            .first()
            .copied()
            .unwrap_or(config.format);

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

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("astra-ui-sdf-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/shader.wgsl").into()),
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
                    format: target_format,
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

        let blit_verts = fullscreen_blit_vertices(1.0, 1.0);
        let blit_vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("astra-blit-vbuf"),
            contents: bytemuck::cast_slice(&blit_verts),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let backdrop_vbuf = ReusableVertexBuffer::new(device, "astra-backdrop-vbuf", 4096);
        let overlay_pre_vbuf = ReusableVertexBuffer::new(device, "astra-overlay-pre-vbuf", 128);
        let overlay_vbuf = ReusableVertexBuffer::new(device, "astra-overlay-vbuf", 256);

        Ok(Self {
            surface,
            target_format,
            gpu,
            config,
            pipeline,
            blit_pipeline: None,
            atlas_texture,
            atlas_bind_group,
            layer_bgl,
            layer_sampler,
            layers: None,
            layers_backdrop_valid: false,
            layers_uv_size: (0, 0),
            last_glass_used_at: None,
            backdrop_vbuf_atlas_epoch: text_engine.atlas_epoch(),
            glass: None,
            image_pipeline: None,
            video_pool: None,
            video_pipeline: None,
            effect_quality: EffectQuality::Ultra,
            backdrop_vbuf,
            overlay_pre_vbuf,
            overlay_vbuf,
            blit_vbuf,
            text_engine,
            scale_factor,
            surface_dirty: false,
            last_resize_at: web_time::Instant::now(),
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
            backdrop_image_batches: Vec::new(),
            overlay_image_batches: Vec::new(),
            overlay_pre_order: Vec::new(),
            overlay_post_order: Vec::new(),
            overlay_video_cmds: Vec::new(),
            bd_scratch: Default::default(),
            ov_pre_scratch: Default::default(),
            ov_scratch: Default::default(),
            stats: GpuFrameStats {
                last_path: "init",
                ..GpuFrameStats::default()
            },
            last_quad_count: 0,
            frames_presented: 0,
            #[cfg(not(target_arch = "wasm32"))]
            capture: None,
        })
    }
}

pub(super) fn create_blit_pipeline(
    device: &wgpu::Device,
    layer_bgl: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let blit_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("astra-blit-shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../../shaders/blit.wgsl").into()),
    });
    let blit_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("astra-blit-pipeline-layout"),
        bind_group_layouts: &[layer_bgl],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                format,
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
    })
}

pub(super) fn fullscreen_blit_vertices(u_max: f32, v_max: f32) -> [Vertex; 6] {
    let c = [1.0, 1.0, 1.0, 1.0];
    let half = [1.0, 1.0];
    let p = [0.0, 0.0, 4.0, 0.0];
    [
        Vertex {
            pos: [-1.0, 1.0],
            color: c,
            uv: [0.0, 0.0],
            rect_half_size: half,
            params: p,
        },
        Vertex {
            pos: [-1.0, -1.0],
            color: c,
            uv: [0.0, v_max],
            rect_half_size: half,
            params: p,
        },
        Vertex {
            pos: [1.0, 1.0],
            color: c,
            uv: [u_max, 0.0],
            rect_half_size: half,
            params: p,
        },
        Vertex {
            pos: [1.0, 1.0],
            color: c,
            uv: [u_max, 0.0],
            rect_half_size: half,
            params: p,
        },
        Vertex {
            pos: [-1.0, -1.0],
            color: c,
            uv: [0.0, v_max],
            rect_half_size: half,
            params: p,
        },
        Vertex {
            pos: [1.0, -1.0],
            color: c,
            uv: [u_max, v_max],
            rect_half_size: half,
            params: p,
        },
    ]
}
