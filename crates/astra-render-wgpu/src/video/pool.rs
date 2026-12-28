//! GPU video texture pool supporting Tier 2 planar YUV (`NV12`, `I420`) texture recycling
//! and Tier 1 zero-copy [`ExternalVideoTexture`] registration.

use super::external::{ExternalTextureSource, ExternalVideoTexture};
use super::tracker::{PoolAction, VideoPoolConfig, VideoPoolStats, VideoPoolTracker};
use super::types::{VideoColorRange, VideoColorSpace, VideoPlaneFormat};
use std::collections::{HashMap, VecDeque};

/// Bind group layouts and linear sampler shared between [`VideoTexturePool`] and [`super::VideoPipeline`].
pub struct VideoBindGroupLayouts {
    pub nv12: wgpu::BindGroupLayout,
    pub i420: wgpu::BindGroupLayout,
    pub rgba: wgpu::BindGroupLayout,
    pub sampler: wgpu::Sampler,
}

impl VideoBindGroupLayouts {
    /// Creates the `NV12`, `I420`, and `RGBA` bind group layouts and linear clamp sampler.
    #[must_use]
    pub fn new(device: &wgpu::Device) -> Self {
        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                multisampled: false,
                view_dimension: wgpu::TextureViewDimension::D2,
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
            },
            count: None,
        };
        let samp_entry = wgpu::BindGroupLayoutEntry {
            binding: 3,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };

        let nv12 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("astra-video-nv12-bgl"),
            entries: &[tex_entry(0), tex_entry(1), samp_entry],
        });
        let i420 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("astra-video-i420-bgl"),
            entries: &[tex_entry(0), tex_entry(1), tex_entry(2), samp_entry],
        });
        let rgba = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("astra-video-rgba-bgl"),
            entries: &[tex_entry(0), samp_entry],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("astra-video-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });

        Self {
            nv12,
            i420,
            rgba,
            sampler,
        }
    }
}

pub(crate) struct GpuVideoSlot {
    pub(crate) format: VideoPlaneFormat,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) bind_group: wgpu::BindGroup,
    pub(crate) planes: Vec<wgpu::Texture>,
    pub(crate) external_source: Option<ExternalTextureSource>,
    pub(crate) color_space: VideoColorSpace,
    pub(crate) color_range: VideoColorRange,
}

/// GPU texture pool for Tier 2 planar YUV (`NV12`/`I420`) and Tier 1 external GPU video frames.
pub struct VideoTexturePool {
    pub(super) layouts: VideoBindGroupLayouts,
    pub(super) tracker: VideoPoolTracker,
    pub(super) active: HashMap<u64, GpuVideoSlot>,
    pub(super) idle: VecDeque<GpuVideoSlot>,
    max_idle_slots: usize,
}

impl VideoTexturePool {
    /// Creates a new video texture pool with the given capacity configuration.
    #[must_use]
    pub fn new(device: &wgpu::Device, config: VideoPoolConfig) -> Self {
        Self {
            layouts: VideoBindGroupLayouts::new(device),
            tracker: VideoPoolTracker::new(config),
            active: HashMap::new(),
            idle: VecDeque::new(),
            max_idle_slots: config.max_idle_slots,
        }
    }

    /// Borrows the bind group layouts and sampler used by this pool.
    #[must_use]
    pub fn layouts(&self) -> &VideoBindGroupLayouts {
        &self.layouts
    }

    /// Uploads a Tier 2 `NV12` frame (`Y` R8 + interleaved `UV` RG8), reusing GPU textures in place
    /// whenever `(width, height)` match for zero steady-state allocations.
    #[allow(clippy::too_many_arguments)]
    pub fn upload_nv12(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        surface_id: u64,
        width: u32,
        height: u32,
        y_plane: &[u8],
        y_stride: u32,
        uv_plane: &[u8],
        uv_stride: u32,
    ) -> bool {
        let uv_w = width.div_ceil(2);
        let uv_h = height.div_ceil(2);
        if !validate_plane(y_plane, y_stride, width, height)
            || !validate_plane(uv_plane, uv_stride, uv_w * 2, uv_h)
        {
            return false;
        }
        let (action, evicted) =
            self.tracker
                .plan_upload(surface_id, VideoPlaneFormat::Nv12, width, height);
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
                let created = allocate_nv12_slot(device, &self.layouts, width, height);
                self.active.entry(surface_id).or_insert(created)
            }
        };

        write_plane(queue, &slot.planes[0], y_plane, y_stride, width, height);
        write_plane(queue, &slot.planes[1], uv_plane, uv_stride, uv_w, uv_h);
        true
    }

    /// Uploads a Tier 2 `I420` frame (`Y` R8 + `U` R8 + `V` R8), reusing GPU textures in place
    /// whenever `(width, height)` match for zero steady-state allocations.
    #[allow(clippy::too_many_arguments)]
    pub fn upload_i420(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        surface_id: u64,
        width: u32,
        height: u32,
        y_plane: &[u8],
        y_stride: u32,
        u_plane: &[u8],
        u_stride: u32,
        v_plane: &[u8],
        v_stride: u32,
    ) -> bool {
        let cw = width.div_ceil(2);
        let ch = height.div_ceil(2);
        if !validate_plane(y_plane, y_stride, width, height)
            || !validate_plane(u_plane, u_stride, cw, ch)
            || !validate_plane(v_plane, v_stride, cw, ch)
        {
            return false;
        }
        let (action, evicted) =
            self.tracker
                .plan_upload(surface_id, VideoPlaneFormat::I420, width, height);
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
                let created = allocate_i420_slot(device, &self.layouts, width, height);
                self.active.entry(surface_id).or_insert(created)
            }
        };

        write_plane(queue, &slot.planes[0], y_plane, y_stride, width, height);
        write_plane(queue, &slot.planes[1], u_plane, u_stride, cw, ch);
        write_plane(queue, &slot.planes[2], v_plane, v_stride, cw, ch);
        true
    }

    /// Registers a Tier 1 zero-copy external GPU texture for `surface_id`.
    pub fn register_external_texture(
        &mut self,
        device: &wgpu::Device,
        surface_id: u64,
        external: ExternalVideoTexture,
    ) {
        let format = external.plane_format();
        let evicted =
            self.tracker
                .record_external(surface_id, format, external.width, external.height);
        self.apply_evictions(&evicted);
        self.park_replaced(surface_id);

        let bind_group = build_external_bind_group(device, &self.layouts, &external);
        let mut planes = Vec::new();
        if let Some(t) = external.owned_primary {
            planes.push(t);
        }
        if let Some(t) = external.owned_secondary {
            planes.push(t);
        }

        self.active.insert(
            surface_id,
            GpuVideoSlot {
                format,
                width: external.width,
                height: external.height,
                bind_group,
                planes,
                external_source: Some(external.source),
                color_space: external.color_space,
                color_range: external.color_range,
            },
        );
    }

    /// Releases a video surface, parking Tier 2 plane textures into the idle pool for reuse.
    pub fn release_surface(&mut self, surface_id: u64) -> bool {
        let Some(park_idle) = self.tracker.release(surface_id) else {
            return false;
        };
        if let Some(slot) = self.active.remove(&surface_id) {
            if park_idle && slot.external_source.is_none() {
                self.push_idle_slot(slot);
            }
        }
        true
    }

    /// Returns `(width, height, format)` for a live video surface if present.
    #[must_use]
    pub fn surface_info(&self, surface_id: u64) -> Option<(u32, u32, VideoPlaneFormat)> {
        self.active
            .get(&surface_id)
            .map(|s| (s.width, s.height, s.format))
    }

    /// Returns `(color_space, color_range)` configured for a live video surface.
    #[must_use]
    pub fn surface_color(&self, surface_id: u64) -> Option<(VideoColorSpace, VideoColorRange)> {
        self.active
            .get(&surface_id)
            .map(|s| (s.color_space, s.color_range))
    }

    /// Returns `true` if `surface_id` is backed by a Tier 1 external GPU texture.
    #[must_use]
    pub fn is_external(&self, surface_id: u64) -> bool {
        self.active
            .get(&surface_id)
            .is_some_and(|s| s.external_source.is_some())
    }

    /// Returns allocation, reuse, and eviction statistics.
    #[must_use]
    pub fn stats(&self) -> VideoPoolStats {
        self.tracker.stats()
    }

    pub(crate) fn get_slot(&self, surface_id: u64) -> Option<&GpuVideoSlot> {
        self.active.get(&surface_id)
    }

    pub(super) fn park_replaced(&mut self, surface_id: u64) {
        if let Some(old) = self.active.remove(&surface_id) {
            if old.external_source.is_none() {
                self.push_idle_slot(old);
            }
        }
    }

    pub(super) fn apply_evictions(&mut self, evicted: &[u64]) {
        for &id in evicted {
            if let Some(slot) = self.active.remove(&id) {
                if slot.external_source.is_none() {
                    self.push_idle_slot(slot);
                }
            }
        }
    }

    fn push_idle_slot(&mut self, slot: GpuVideoSlot) {
        if self.max_idle_slots == 0 {
            return;
        }
        while self.idle.len() >= self.max_idle_slots {
            self.idle.pop_front();
        }
        self.idle.push_back(slot);
    }
}

pub(super) fn validate_plane(data: &[u8], stride: u32, min_row_bytes: u32, rows: u32) -> bool {
    min_row_bytes > 0
        && rows > 0
        && stride >= min_row_bytes
        && data.len() >= (stride as usize).saturating_mul(rows as usize)
}

pub(super) fn create_plane_texture(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

pub(super) fn tex_binding(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

pub(super) fn samp_binding(sampler: &wgpu::Sampler) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding: 3,
        resource: wgpu::BindingResource::Sampler(sampler),
    }
}

fn build_external_bind_group(
    device: &wgpu::Device,
    layouts: &VideoBindGroupLayouts,
    external: &ExternalVideoTexture,
) -> wgpu::BindGroup {
    match &external.secondary_uv_view {
        Some(uv_view) => device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("astra-video-ext-nv12-bg"),
            layout: &layouts.nv12,
            entries: &[
                tex_binding(0, &external.primary_view),
                tex_binding(1, uv_view),
                samp_binding(&layouts.sampler),
            ],
        }),
        None => device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("astra-video-ext-rgba-bg"),
            layout: &layouts.rgba,
            entries: &[
                tex_binding(0, &external.primary_view),
                samp_binding(&layouts.sampler),
            ],
        }),
    }
}

fn allocate_nv12_slot(
    device: &wgpu::Device,
    layouts: &VideoBindGroupLayouts,
    width: u32,
    height: u32,
) -> GpuVideoSlot {
    let y_tex = create_plane_texture(device, "astra-video-y", width, height, wgpu::TextureFormat::R8Unorm);
    let uv_tex = create_plane_texture(
        device,
        "astra-video-uv",
        width.div_ceil(2),
        height.div_ceil(2),
        wgpu::TextureFormat::Rg8Unorm,
    );
    let y_view = y_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let uv_view = uv_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("astra-video-nv12-bg"),
        layout: &layouts.nv12,
        entries: &[
            tex_binding(0, &y_view),
            tex_binding(1, &uv_view),
            samp_binding(&layouts.sampler),
        ],
    });
    GpuVideoSlot {
        format: VideoPlaneFormat::Nv12,
        width,
        height,
        bind_group,
        planes: vec![y_tex, uv_tex],
        external_source: None,
        color_space: VideoColorSpace::Bt709,
        color_range: VideoColorRange::Limited,
    }
}

fn allocate_i420_slot(
    device: &wgpu::Device,
    layouts: &VideoBindGroupLayouts,
    width: u32,
    height: u32,
) -> GpuVideoSlot {
    let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
    let y_tex = create_plane_texture(device, "astra-video-y", width, height, wgpu::TextureFormat::R8Unorm);
    let u_tex = create_plane_texture(device, "astra-video-u", cw, ch, wgpu::TextureFormat::R8Unorm);
    let v_tex = create_plane_texture(device, "astra-video-v", cw, ch, wgpu::TextureFormat::R8Unorm);
    let y_view = y_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let u_view = u_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let v_view = v_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("astra-video-i420-bg"),
        layout: &layouts.i420,
        entries: &[
            tex_binding(0, &y_view),
            tex_binding(1, &u_view),
            tex_binding(2, &v_view),
            samp_binding(&layouts.sampler),
        ],
    });
    GpuVideoSlot {
        format: VideoPlaneFormat::I420,
        width,
        height,
        bind_group,
        planes: vec![y_tex, u_tex, v_tex],
        external_source: None,
        color_space: VideoColorSpace::Bt709,
        color_range: VideoColorRange::Limited,
    }
}

pub(super) fn write_plane(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    data: &[u8],
    stride: u32,
    width: u32,
    height: u32,
) {
    let bytes = (stride as usize).saturating_mul(height as usize);
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &data[..bytes],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(stride),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}
