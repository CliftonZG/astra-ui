//! Lazy Dual Kawase blur pyramid + single-pass Frosted & Apple-style Liquid Glass pipeline.

use astra_render::Rect;
use bytemuck::{Pod, Zeroable};

#[cfg(test)]
mod tests;

/// Interleaved vertex matching `glass.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GlassVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub screen_uv: [f32; 2],
    pub tint: [f32; 4],
    pub rect_half_size: [f32; 2],
    /// `(radius, refraction, dispersion, rim_light)`
    pub params0: [f32; 4],
    /// `(thickness, saturation, mode [0=frosted, 1=liquid], physical blur radius)`
    pub params1: [f32; 4],
}

impl GlassVertex {
    #[must_use]
    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 8,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 24,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 40,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 48,
                    shader_location: 5,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 64,
                    shader_location: 6,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

/// Texture views sampled and rendered during a glass compositing pass.
pub struct GlassPassTargets<'a> {
    pub backdrop_view: &'a wgpu::TextureView,
    pub target_view: &'a wgpu::TextureView,
}

/// Scissor-grouped glass quads rendered over the cached backdrop.
#[derive(Debug, Clone)]
pub struct GlassBatch {
    pub clip: Option<Rect>,
    pub vertices: Vec<GlassVertex>,
}

/// Pushes a 6-vertex rounded glass quad into `out`.
pub fn push_glass_quad(
    out: &mut Vec<GlassVertex>,
    rect: Rect,
    surface_size: [f32; 2],
    tint: [f32; 4],
    params0: [f32; 4],
    params1: [f32; 4],
) {
    let [surface_w, surface_h] = surface_size;
    let x0 = rect.x / surface_w * 2.0 - 1.0;
    let x1 = (rect.x + rect.width) / surface_w * 2.0 - 1.0;
    let y0 = 1.0 - rect.y / surface_h * 2.0;
    let y1 = 1.0 - (rect.y + rect.height) / surface_h * 2.0;
    let su0 = rect.x / surface_w;
    let su1 = (rect.x + rect.width) / surface_w;
    let sv0 = rect.y / surface_h;
    let sv1 = (rect.y + rect.height) / surface_h;
    let half = [rect.width * 0.5, rect.height * 0.5];

    let v = |px, py, ux, uy, sx, sy| GlassVertex {
        pos: [px, py],
        uv: [ux, uy],
        screen_uv: [sx, sy],
        tint,
        rect_half_size: half,
        params0,
        params1,
    };
    out.extend_from_slice(&[
        v(x0, y0, 0.0, 0.0, su0, sv0),
        v(x0, y1, 0.0, 1.0, su0, sv1),
        v(x1, y0, 1.0, 0.0, su1, sv0),
        v(x1, y0, 1.0, 0.0, su1, sv0),
        v(x0, y1, 0.0, 1.0, su0, sv1),
        v(x1, y1, 1.0, 1.0, su1, sv1),
    ]);
}

/// GPU Dual Kawase blur pyramid + Liquid Glass compositor.
pub struct GlassPipeline {
    down_pipeline: wgpu::RenderPipeline,
    up_pipeline: wgpu::RenderPipeline,
    glass_pipeline: wgpu::RenderPipeline,
    kawase_bgl: wgpu::BindGroupLayout,
    glass_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    offsets: [wgpu::Buffer; 7],
    pyramid: Option<[wgpu::TextureView; 4]>,
    format: wgpu::TextureFormat,
    size: (u32, u32),
    glass_vbuf: wgpu::Buffer,
    glass_vbuf_cap: u64,
    blur_dirty: bool,
    pub blur_rebuilds: u64,
}

impl GlassPipeline {
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("astra-glass-linear-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });

        let kawase_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("astra-kawase-bgl"),
            entries: &[
                tex_entry(0),
                samp_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let glass_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("astra-glass-bgl"),
            entries: &[tex_entry(0), tex_entry(1), samp_entry(2), tex_entry(3)],
        });

        let kawase_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("astra-kawase-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/kawase.wgsl").into()),
        });
        let kawase_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("astra-kawase-layout"),
            bind_group_layouts: &[&kawase_bgl],
            push_constant_ranges: &[],
        });
        let down_pipeline = make_fs_pipeline(
            device,
            &kawase_layout,
            &kawase_shader,
            "fs_down",
            format,
            None,
            &[],
        );
        let up_pipeline = make_fs_pipeline(
            device,
            &kawase_layout,
            &kawase_shader,
            "fs_up",
            format,
            None,
            &[],
        );

        let glass_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("astra-glass-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/glass.wgsl").into()),
        });
        let glass_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("astra-glass-layout"),
            bind_group_layouts: &[&glass_bgl],
            push_constant_ranges: &[],
        });
        let glass_pipeline = make_fs_pipeline(
            device,
            &glass_layout,
            &glass_shader,
            "fs_main",
            format,
            Some(wgpu::BlendState::ALPHA_BLENDING),
            &[GlassVertex::desc()],
        );

        let make_ubuf = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };

        let glass_vbuf_cap = (256 * std::mem::size_of::<GlassVertex>()) as u64;
        let glass_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("astra-glass-vbuf"),
            size: glass_vbuf_cap,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            down_pipeline,
            up_pipeline,
            glass_pipeline,
            kawase_bgl,
            glass_bgl,
            sampler,
            offsets: std::array::from_fn(|_| make_ubuf("astra-kawase-offset")),
            pyramid: None,
            format,
            size: (width, height),
            glass_vbuf,
            glass_vbuf_cap,
            blur_dirty: true,
            blur_rebuilds: 0,
        }
    }

    pub fn mark_blur_dirty(&mut self) {
        self.blur_dirty = true;
    }

    pub fn resize(
        &mut self,
        _device: &wgpu::Device,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) {
        self.format = format;
        self.size = (width, height);
        // Drop stale targets immediately and re-allocate only when a glass quad actually draws.
        self.pyramid = None;
        self.blur_dirty = true;
    }

    /// Rebuilds the cached Dual Kawase blur pyramid ONLY when `backdrop_tex` changed.
    pub fn rebuild_blur_if_needed(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        backdrop_view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) {
        if !self.blur_dirty && self.pyramid.is_some() {
            return;
        }
        // Preserve a soft, shallow sample for the lens at half resolution.
        // Reuse the smaller targets for the deep blur instead of widening a
        // sparse kernel, which repeats high-contrast text in the backdrop.
        if self.pyramid.is_none() || self.size != (width, height) {
            self.size = (width, height);
            self.pyramid = Some(create_pyramid_views(device, self.format, width, height));
        }
        let Some([half, quarter, eighth, sixteenth]) = self.pyramid.as_ref() else {
            return;
        };
        let passes = [
            (backdrop_view, half, 1, &self.down_pipeline),
            (half, quarter, 2, &self.down_pipeline),
            (quarter, half, 4, &self.up_pipeline),
            (quarter, eighth, 4, &self.down_pipeline),
            (eighth, sixteenth, 8, &self.down_pipeline),
            (sixteenth, eighth, 16, &self.up_pipeline),
            (eighth, quarter, 8, &self.up_pipeline),
        ];
        for ((src, dst, divisor, pipeline), buffer) in passes.into_iter().zip(&self.offsets) {
            let dx = 1.0 / (width / divisor).max(1) as f32;
            let dy = 1.0 / (height / divisor).max(1) as f32;
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&[dx, dy, 0.0, 0.0]));
            self.run_kawase_pass(device, encoder, src, dst, buffer, pipeline);
        }

        self.blur_dirty = false;
        self.blur_rebuilds += 1;
    }

    /// Uploads glass quads and draws them onto `targets.target_view` with optional scissor filtering.
    pub fn draw_glass_pass(
        &mut self,
        gpu: &crate::GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        targets: GlassPassTargets<'_>,
        batches: &[GlassBatch],
        scissors: &[(Option<Rect>, u32, u32, u32, u32)],
    ) {
        let device = &gpu.device;
        let queue = &gpu.queue;
        let backdrop_view = targets.backdrop_view;
        let target_view = targets.target_view;
        let mut verts = Vec::new();
        for b in batches {
            verts.extend_from_slice(&b.vertices);
        }
        if verts.is_empty() || scissors.is_empty() {
            return;
        }
        let bytes = bytemuck::cast_slice(&verts);
        let needed = bytes.len() as u64;
        if needed > self.glass_vbuf_cap {
            let cap = needed.next_power_of_two().max(self.glass_vbuf_cap * 2);
            self.glass_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("astra-glass-vbuf"),
                size: cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.glass_vbuf_cap = cap;
        }
        queue.write_buffer(&self.glass_vbuf, 0, bytes);

        let Some(pyramid) = self.pyramid.as_ref() else {
            return;
        };
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("astra-glass-bg"),
            layout: &self.glass_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(backdrop_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&pyramid[1]),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&pyramid[0]),
                },
            ],
        });

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("astra-glass-pass"),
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
        pass.set_pipeline(&self.glass_pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.set_vertex_buffer(0, self.glass_vbuf.slice(..));
        for &(_, sx, sy, sw, sh) in scissors {
            if sw > 0 && sh > 0 {
                pass.set_scissor_rect(sx, sy, sw, sh);
                pass.draw(0..verts.len() as u32, 0..1);
            }
        }
    }

    fn run_kawase_pass(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        src: &wgpu::TextureView,
        dst: &wgpu::TextureView,
        ubuf: &wgpu::Buffer,
        pipeline: &wgpu::RenderPipeline,
    ) {
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("astra-kawase-bg"),
            layout: &self.kawase_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(src),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: ubuf.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("astra-kawase-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn tex_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            multisampled: false,
            view_dimension: wgpu::TextureViewDimension::D2,
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
        },
        count: None,
    }
}

fn samp_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn make_fs_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    fs_entry: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    buffers: &[wgpu::VertexBufferLayout<'_>],
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs_entry),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs_entry),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

fn create_pyramid_views(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
) -> [wgpu::TextureView; 4] {
    let mk = |label, w: u32, h: u32| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w.max(1),
                    height: h.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    };
    std::array::from_fn(|i| mk("astra-blur-level", width >> (i + 1), height >> (i + 1)))
}
