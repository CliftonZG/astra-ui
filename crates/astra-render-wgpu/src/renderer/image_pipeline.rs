//! Cached RGBA8 GPU texture store and rounded-corner SDF image draw pipeline.
//!
//! Ready for `RoundedImage` / `ImageBlit` display-list commands. Textures are uploaded as
//! [`wgpu::TextureFormat::Rgba8UnormSrgb`] so sampled sRGB image pixels decode cleanly to
//! linear light space on `*Srgb` swapchains without washout.

use astra_render::Rect;
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;

/// Interleaved vertex layout matching `image.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ImageVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub rect_half_size: [f32; 2],
    /// `(radius, opacity, unused, unused)`
    pub params: [f32; 4],
}

impl ImageVertex {
    /// Vertex buffer descriptor matching `image.wgsl`.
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
            ],
        }
    }
}

/// Pushes a 6-vertex rounded-corner image quad in NDC space into `out`.
pub fn push_image_quad(
    out: &mut Vec<ImageVertex>,
    rect: Rect,
    surface_w: f32,
    surface_h: f32,
    radius: f32,
    opacity: f32,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 || surface_w <= 0.0 || surface_h <= 0.0 {
        return;
    }
    let (x0, x1) = (
        (rect.x / surface_w) * 2.0 - 1.0,
        ((rect.x + rect.width) / surface_w) * 2.0 - 1.0,
    );
    let (y0, y1) = (
        1.0 - (rect.y / surface_h) * 2.0,
        1.0 - ((rect.y + rect.height) / surface_h) * 2.0,
    );
    let rect_half_size = [rect.width * 0.5, rect.height * 0.5];
    let params = [radius.max(0.0), opacity.clamp(0.0, 1.0), 0.0, 0.0];
    let v = |px, py, ux, uy| ImageVertex {
        pos: [px, py],
        uv: [ux, uy],
        rect_half_size,
        params,
    };
    out.extend_from_slice(&[
        v(x0, y0, 0.0, 0.0),
        v(x0, y1, 0.0, 1.0),
        v(x1, y0, 1.0, 0.0),
        v(x1, y0, 1.0, 0.0),
        v(x0, y1, 0.0, 1.0),
        v(x1, y1, 1.0, 1.0),
    ]);
}

/// Clip-grouped quad batch targeting a single cached GPU image texture.
#[derive(Debug, Clone)]
pub struct ImageDrawBatch {
    pub clip: Option<Rect>,
    pub texture_id: u64,
    pub vertices: Vec<ImageVertex>,
}

struct CachedTexture {
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    width: u32,
    height: u32,
}

/// GPU RGBA8 texture cache paired with a rounded-corner SDF image render pipeline.
pub struct ImagePipeline {
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    textures: HashMap<u64, CachedTexture>,
    vbuf: wgpu::Buffer,
    vbuf_cap: u64,
}

impl ImagePipeline {
    /// Creates the rounded-corner image pipeline targeting `format`.
    #[must_use]
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("astra-image-bgl"),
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
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("astra-image-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("astra-image-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/image.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("astra-image-pipeline-layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("astra-image-pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[ImageVertex::desc()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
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
        });
        let vbuf_cap = (std::mem::size_of::<ImageVertex>() * 64) as u64;
        let vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("astra-image-vbuf"),
            size: vbuf_cap,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            bgl,
            sampler,
            textures: HashMap::new(),
            vbuf,
            vbuf_cap,
        }
    }

    /// Uploads or replaces an RGBA8 sRGB image in the GPU texture cache.
    pub fn upload_rgba(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: u64,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) {
        let expected = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        if width == 0 || height == 0 || rgba.len() < expected {
            return;
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("astra-cached-image"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba[..expected],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("astra-image-bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        self.textures.insert(
            id,
            CachedTexture {
                _texture: texture,
                bind_group,
                width,
                height,
            },
        );
    }

    /// Recycles an existing texture slot from `old_id` into `new_id` when dimensions match,
    /// avoiding GPU texture/bind-group allocation and Metal/Vulkan heap churn.
    pub fn recycle_rgba(
        &mut self,
        gpu: &crate::GpuContext,
        old_id: u64,
        new_id: u64,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) {
        let expected = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        if width == 0 || height == 0 || rgba.len() < expected {
            return;
        }
        if let Some(reused) = self.textures.remove(&old_id) {
            if reused.width == width && reused.height == height {
                let size = wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                };
                gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &reused._texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &rgba[..expected],
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                    size,
                );
                self.textures.insert(new_id, reused);
                return;
            }
        }
        self.upload_rgba(&gpu.device, &gpu.queue, new_id, width, height, rgba);
    }

    /// Removes a cached texture by `id`, returning `true` if it was present.
    pub fn remove(&mut self, id: u64) -> bool {
        self.textures.remove(&id).is_some()
    }

    /// Returns the dimensions `(width, height)` of a cached image if present.
    #[must_use]
    pub fn dimensions(&self, id: u64) -> Option<(u32, u32)> {
        self.textures.get(&id).map(|t| (t.width, t.height))
    }

    /// Number of images currently cached on the GPU.
    #[must_use]
    pub fn len(&self) -> usize {
        self.textures.len()
    }

    /// Returns `true` when no images are cached.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.textures.is_empty()
    }

    /// Clears all cached GPU image textures.
    pub fn clear(&mut self) {
        self.textures.clear();
    }

    /// Packs all `batches` into the shared vertex buffer with a single `queue.write_buffer` call
    /// so multiple images never overwrite each other before `queue.submit()`.
    ///
    /// Returns `(batch_index, texture_id, byte_offset, vertex_count)` entries ready for
    /// [`Self::draw_uploaded_batch`].
    pub fn upload_batches(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        batches: &[ImageDrawBatch],
    ) -> Vec<(usize, u64, u64, u32)> {
        let mut all_verts: Vec<ImageVertex> = Vec::new();
        let mut draws: Vec<(usize, u64, u64, u32)> = Vec::with_capacity(batches.len());
        let stride = std::mem::size_of::<ImageVertex>() as u64;
        for (idx, b) in batches.iter().enumerate() {
            if b.vertices.is_empty() || !self.textures.contains_key(&b.texture_id) {
                continue;
            }
            let offset = (all_verts.len() as u64) * stride;
            all_verts.extend_from_slice(&b.vertices);
            draws.push((idx, b.texture_id, offset, b.vertices.len() as u32));
        }
        if all_verts.is_empty() {
            return draws;
        }
        let bytes = bytemuck::cast_slice(&all_verts);
        let needed = bytes.len() as u64;
        if needed > self.vbuf_cap {
            self.vbuf_cap = needed.next_power_of_two();
            self.vbuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("astra-image-vbuf"),
                size: self.vbuf_cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        queue.write_buffer(&self.vbuf, 0, bytes);
        draws
    }

    /// Draws one previously uploaded image batch inside an active render pass.
    pub fn draw_uploaded_batch<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        texture_id: u64,
        byte_offset: u64,
        vert_count: u32,
    ) {
        let Some(tex) = self.textures.get(&texture_id) else {
            return;
        };
        let end = byte_offset + (vert_count as u64) * std::mem::size_of::<ImageVertex>() as u64;
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &tex.bind_group, &[]);
        pass.set_vertex_buffer(0, self.vbuf.slice(byte_offset..end));
        pass.draw(0..vert_count, 0..1);
    }

    /// Draws cached image `id` into `pass` using rounded-corner SDF quads in `vertices`.
    pub fn draw_image<'a>(
        &'a mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'a>,
        id: u64,
        vertices: &[ImageVertex],
    ) {
        if vertices.is_empty() || !self.textures.contains_key(&id) {
            return;
        }
        let bytes = bytemuck::cast_slice(vertices);
        let needed = bytes.len() as u64;
        if needed > self.vbuf_cap {
            self.vbuf_cap = needed.next_power_of_two();
            self.vbuf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("astra-image-vbuf"),
                size: self.vbuf_cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        queue.write_buffer(&self.vbuf, 0, bytes);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.textures[&id].bind_group, &[]);
        pass.set_vertex_buffer(0, self.vbuf.slice(..needed));
        pass.draw(0..vertices.len() as u32, 0..1);
    }
}
