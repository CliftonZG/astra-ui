//! Retained offscreen layer textures and grow-only GPU vertex buffers (zero blink allocations).

use crate::tessellator::Vertex;

/// Grow-only GPU vertex buffer updated via `queue.write_buffer` to avoid steady-state allocations.
pub struct ReusableVertexBuffer {
    buffer: wgpu::Buffer,
    capacity_bytes: u64,
    label: &'static str,
}

impl ReusableVertexBuffer {
    /// Creates a pre-allocated vertex buffer with `initial_vertices` capacity.
    #[must_use]
    pub fn new(device: &wgpu::Device, label: &'static str, initial_vertices: usize) -> Self {
        let stride = std::mem::size_of::<Vertex>() as u64;
        let capacity_bytes = (initial_vertices.max(64) as u64) * stride;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: capacity_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            buffer,
            capacity_bytes,
            label,
        }
    }

    /// Uploads `vertices` in-place, reallocating only when capacity must grow.
    pub fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, vertices: &[Vertex]) {
        if vertices.is_empty() {
            return;
        }
        let bytes = bytemuck::cast_slice(vertices);
        let needed = bytes.len() as u64;
        if needed > self.capacity_bytes {
            let next_cap = needed.next_power_of_two().max(self.capacity_bytes * 2);
            self.buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: next_cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.capacity_bytes = next_cap;
        }
        queue.write_buffer(&self.buffer, 0, bytes);
    }

    #[must_use]
    pub fn buffer(&self) -> &wgpu::Buffer {
        &self.buffer
    }
}

/// Pair of retained offscreen textures enabling exact partial-damage overlay compositing.
pub struct LayerSurfaceCache {
    pub backdrop_tex: wgpu::Texture,
    pub backdrop_view: wgpu::TextureView,
    pub composed_tex: wgpu::Texture,
    pub composed_view: wgpu::TextureView,
    pub composed_bind_group: wgpu::BindGroup,
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
}

impl LayerSurfaceCache {
    /// Allocates both retained offscreen layer textures for the given physical dimensions.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let desc = |label| wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        };

        let backdrop_tex = device.create_texture(&desc("astra-retained-backdrop"));
        let backdrop_view = backdrop_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let composed_tex = device.create_texture(&desc("astra-retained-composed"));
        let composed_view = composed_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let composed_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("astra-composed-bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&composed_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });

        Self {
            backdrop_tex,
            backdrop_view,
            composed_tex,
            composed_view,
            composed_bind_group,
            width: w,
            height: h,
            format,
        }
    }
}

/// Real-time GPU compositing telemetry proving partial-damage hits vs full backdrop rebuilds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GpuFrameStats {
    pub last_path: &'static str,
    pub backdrop_cache_hits: u64,
    pub full_backdrop_renders: u64,
    pub overlay_vertices: usize,
    pub damage_pixels: u64,
    pub total_pixels: u64,
}
