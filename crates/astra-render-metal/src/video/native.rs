//! Apple Metal (`macOS` / `iOS`) video render pipeline and zero-copy `IOSurface` plane pool.

use super::{
    CvPixelBufferPlaneDesc, MetalVideoColorRange, MetalVideoColorSpace, MetalVideoPlaneFormat,
    MetalVideoVertex, VIDEO_YUV_MSL,
};
use core::ffi::c_void;
use metal::foreign_types::ForeignType;
use metal::{
    Device, MTLBlendFactor, MTLBlendOperation, MTLOrigin, MTLPixelFormat, MTLPrimitiveType,
    MTLRegion, MTLSamplerAddressMode, MTLSamplerMinMagFilter, MTLSize, MTLTextureUsage,
    MTLVertexFormat, MTLVertexStepFunction, RenderCommandEncoderRef, RenderPipelineDescriptor,
    RenderPipelineState, SamplerDescriptor, SamplerState, Texture, TextureDescriptor,
    VertexDescriptor,
};
use objc::runtime::Object;
use objc::{msg_send, sel, sel_impl};
use std::collections::HashMap;

/// Compiled native Metal YUV (`NV12` / `I420`) and RGBA video render pipelines.
pub struct MetalVideoPipeline {
    pub nv12_state: RenderPipelineState,
    pub i420_state: RenderPipelineState,
    pub rgba_state: RenderPipelineState,
    pub sampler: SamplerState,
}

impl MetalVideoPipeline {
    /// Loads `video_yuv` from the AOT `.metallib` (or compiles MSL as fallback).
    pub fn new(device: &Device, pixel_format: MTLPixelFormat) -> Result<Self, String> {
        let library = crate::pipelines::library::native::load_shader_library(
            device,
            VIDEO_YUV_MSL,
            "video_yuv",
        )?;
        let nv12_state = build_state(
            device,
            &library,
            "fs_video_nv12",
            "astra-metal-video-nv12",
            pixel_format,
        )?;
        let i420_state = build_state(
            device,
            &library,
            "fs_video_i420",
            "astra-metal-video-i420",
            pixel_format,
        )?;
        let rgba_state = build_state(
            device,
            &library,
            "fs_video_rgba",
            "astra-metal-video-rgba",
            pixel_format,
        )?;

        let samp = SamplerDescriptor::new();
        samp.set_min_filter(MTLSamplerMinMagFilter::Linear);
        samp.set_mag_filter(MTLSamplerMinMagFilter::Linear);
        samp.set_address_mode_s(MTLSamplerAddressMode::ClampToEdge);
        samp.set_address_mode_t(MTLSamplerAddressMode::ClampToEdge);
        let sampler = device.new_sampler(&samp);

        Ok(Self {
            nv12_state,
            i420_state,
            rgba_state,
            sampler,
        })
    }

    /// Encodes a single rounded video quad into `encoder` for `surface`.
    pub fn encode_draw(
        &self,
        encoder: &RenderCommandEncoderRef,
        surface: &MetalVideoSurface,
        instance: &MetalVideoVertex,
    ) {
        let state = match surface.format {
            MetalVideoPlaneFormat::Nv12 => &self.nv12_state,
            MetalVideoPlaneFormat::I420 => &self.i420_state,
            MetalVideoPlaneFormat::Rgba8 => &self.rgba_state,
        };
        encoder.set_render_pipeline_state(state);
        encoder.set_vertex_bytes(
            0,
            std::mem::size_of::<MetalVideoVertex>() as u64,
            std::ptr::from_ref(instance).cast(),
        );
        for (idx, tex) in surface.planes.iter().enumerate() {
            encoder.set_fragment_texture(idx as u64, Some(tex));
        }
        encoder.set_fragment_sampler_state(0, Some(&self.sampler));
        encoder.draw_primitives(MTLPrimitiveType::TriangleStrip, 0, 4);
    }
}

/// Resident Metal plane textures for one video surface (Tier 1 zero-copy or Tier 2 uploaded).
pub struct MetalVideoSurface {
    pub format: MetalVideoPlaneFormat,
    pub width: u32,
    pub height: u32,
    pub planes: Vec<Texture>,
    pub is_zero_copy: bool,
    pub color_space: MetalVideoColorSpace,
    pub color_range: MetalVideoColorRange,
}

/// Creates a zero-copy `MTLTexture` backed by a specific `IOSurfaceRef` plane
/// (typically obtained from `CVPixelBufferGetIOSurface`).
///
/// # Safety
/// `iosurface` must be a valid, non-null `IOSurfaceRef` that outlives any GPU work reading
/// the returned texture and matches `plane_desc` and `pixel_format`.
pub unsafe fn bind_iosurface_plane(
    device: &Device,
    iosurface: *mut c_void,
    plane_desc: CvPixelBufferPlaneDesc,
    pixel_format: MTLPixelFormat,
) -> Result<Texture, String> {
    if iosurface.is_null() {
        return Err("cannot bind null IOSurfaceRef".to_owned());
    }
    if plane_desc.width == 0 || plane_desc.height == 0 {
        return Err("IOSurface plane dimensions must be non-zero".to_owned());
    }
    let desc = TextureDescriptor::new();
    desc.set_pixel_format(pixel_format);
    desc.set_width(u64::from(plane_desc.width));
    desc.set_height(u64::from(plane_desc.height));
    desc.set_usage(MTLTextureUsage::ShaderRead);

    let dev_obj: *mut Object = device.as_ptr().cast();
    let desc_obj: *mut Object = desc.as_ptr().cast();
    let plane = plane_desc.plane_index as usize;
    let raw: *mut metal::MTLTexture = msg_send![
        dev_obj,
        newTextureWithDescriptor: desc_obj
        iosurface: iosurface
        plane: plane
    ];
    if raw.is_null() {
        return Err(format!(
            "MTLDevice newTextureWithDescriptor:iosurface:plane:{plane} returned null"
        ));
    }
    Ok(Texture::from_ptr(raw))
}

/// Pool of Metal video surfaces supporting Tier 1 `IOSurface`/`MTLTexture` zero-copy binding
/// and Tier 2 planar `NV12`/`I420` reuse with zero steady-state reallocations.
#[derive(Default)]
pub struct MetalVideoTexturePool {
    pub(super) surfaces: HashMap<u64, MetalVideoSurface>,
    pub(super) allocations: u64,
    pub(super) reuses: u64,
}

impl MetalVideoTexturePool {
    /// Creates an empty Metal video texture pool.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Binds a bi-planar NV12 `CVPixelBuffer`'s `IOSurfaceRef` directly as zero-copy
    /// `R8Unorm` (plane 0) + `RG8Unorm` (plane 1) `MTLTexture`s.
    ///
    /// # Safety
    /// `iosurface` must be a valid, non-null bi-planar NV12 `IOSurfaceRef`.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn bind_cv_pixel_buffer_nv12(
        &mut self,
        device: &Device,
        surface_id: u64,
        iosurface: *mut c_void,
        width: u32,
        height: u32,
        color_space: MetalVideoColorSpace,
        color_range: MetalVideoColorRange,
    ) -> Result<(), String> {
        let (y_desc, uv_desc) = CvPixelBufferPlaneDesc::nv12_planes(width, height);
        let y_tex = bind_iosurface_plane(device, iosurface, y_desc, MTLPixelFormat::R8Unorm)?;
        let uv_tex = bind_iosurface_plane(device, iosurface, uv_desc, MTLPixelFormat::RG8Unorm)?;
        self.surfaces.insert(
            surface_id,
            MetalVideoSurface {
                format: MetalVideoPlaneFormat::Nv12,
                width,
                height,
                planes: vec![y_tex, uv_tex],
                is_zero_copy: true,
                color_space,
                color_range,
            },
        );
        Ok(())
    }

    /// Registers caller-provided zero-copy `MTLTexture`s (e.g. from `CVMetalTextureCache`).
    pub fn register_external_surface(&mut self, surface_id: u64, surface: MetalVideoSurface) {
        self.surfaces.insert(surface_id, surface);
    }

    /// Uploads Tier 2 `NV12` planes, reusing existing `MTLTexture`s in place when dimensions match.
    #[allow(clippy::too_many_arguments)]
    pub fn upload_nv12(
        &mut self,
        device: &Device,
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
        if !valid_plane(y_plane, y_stride, width, height)
            || !valid_plane(uv_plane, uv_stride, uv_w * 2, uv_h)
        {
            return false;
        }
        let can_reuse = self.surfaces.get(&surface_id).is_some_and(|s| {
            !s.is_zero_copy
                && s.format == MetalVideoPlaneFormat::Nv12
                && s.width == width
                && s.height == height
        });
        if can_reuse {
            self.reuses += 1;
        } else {
            self.allocations += 1;
            let y_tex = alloc_plane(device, width, height, MTLPixelFormat::R8Unorm);
            let uv_tex = alloc_plane(device, uv_w, uv_h, MTLPixelFormat::RG8Unorm);
            self.surfaces.insert(
                surface_id,
                MetalVideoSurface {
                    format: MetalVideoPlaneFormat::Nv12,
                    width,
                    height,
                    planes: vec![y_tex, uv_tex],
                    is_zero_copy: false,
                    color_space: MetalVideoColorSpace::Bt709,
                    color_range: MetalVideoColorRange::Limited,
                },
            );
        }
        let surf = self.surfaces.get(&surface_id).expect("surface present");
        upload_region(&surf.planes[0], width, height, y_plane, y_stride);
        upload_region(&surf.planes[1], uv_w, uv_h, uv_plane, uv_stride);
        true
    }

    /// Uploads Tier 2 `I420` planes, reusing existing `MTLTexture`s in place when dimensions match.
    #[allow(clippy::too_many_arguments)]
    pub fn upload_i420(
        &mut self,
        device: &Device,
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
        if !valid_plane(y_plane, y_stride, width, height)
            || !valid_plane(u_plane, u_stride, cw, ch)
            || !valid_plane(v_plane, v_stride, cw, ch)
        {
            return false;
        }
        let can_reuse = self.surfaces.get(&surface_id).is_some_and(|s| {
            !s.is_zero_copy
                && s.format == MetalVideoPlaneFormat::I420
                && s.width == width
                && s.height == height
        });
        if can_reuse {
            self.reuses += 1;
        } else {
            self.allocations += 1;
            let y_tex = alloc_plane(device, width, height, MTLPixelFormat::R8Unorm);
            let u_tex = alloc_plane(device, cw, ch, MTLPixelFormat::R8Unorm);
            let v_tex = alloc_plane(device, cw, ch, MTLPixelFormat::R8Unorm);
            self.surfaces.insert(
                surface_id,
                MetalVideoSurface {
                    format: MetalVideoPlaneFormat::I420,
                    width,
                    height,
                    planes: vec![y_tex, u_tex, v_tex],
                    is_zero_copy: false,
                    color_space: MetalVideoColorSpace::Bt709,
                    color_range: MetalVideoColorRange::Limited,
                },
            );
        }
        let surf = self.surfaces.get(&surface_id).expect("surface present");
        upload_region(&surf.planes[0], width, height, y_plane, y_stride);
        upload_region(&surf.planes[1], cw, ch, u_plane, u_stride);
        upload_region(&surf.planes[2], cw, ch, v_plane, v_stride);
        true
    }

    /// Returns a reference to the resident surface for `surface_id`.
    #[must_use]
    pub fn get(&self, surface_id: u64) -> Option<&MetalVideoSurface> {
        self.surfaces.get(&surface_id)
    }

    /// Removes and drops the surface for `surface_id`.
    pub fn remove(&mut self, surface_id: u64) -> bool {
        self.surfaces.remove(&surface_id).is_some()
    }

    /// Returns `(allocations, in_place_reuses)` counters.
    #[must_use]
    pub const fn stats(&self) -> (u64, u64) {
        (self.allocations, self.reuses)
    }
}

fn build_state(
    device: &Device,
    library: &metal::Library,
    fs_name: &str,
    label: &str,
    pixel_format: MTLPixelFormat,
) -> Result<RenderPipelineState, String> {
    let vs = library
        .get_function("vs_video", None)
        .map_err(|e| format!("missing vs_video: {e}"))?;
    let fs = library
        .get_function(fs_name, None)
        .map_err(|e| format!("missing {fs_name}: {e}"))?;

    let vdesc = VertexDescriptor::new();
    let attrs = vdesc.attributes();
    let set_attr = |idx: u64, fmt: MTLVertexFormat, offset: u64| {
        let a = attrs.object_at(idx).expect("video instance attr slot");
        a.set_format(fmt);
        a.set_offset(offset);
        a.set_buffer_index(0);
    };
    set_attr(0, MTLVertexFormat::Float4, 0);
    set_attr(1, MTLVertexFormat::Float4, 16);
    set_attr(2, MTLVertexFormat::Float2, 32);
    set_attr(3, MTLVertexFormat::Float4, 40);

    let layout = vdesc.layouts().object_at(0).expect("video instance layout 0");
    layout.set_stride(std::mem::size_of::<MetalVideoVertex>() as u64);
    layout.set_step_function(MTLVertexStepFunction::PerInstance);
    layout.set_step_rate(1);

    let desc = RenderPipelineDescriptor::new();
    desc.set_label(label);
    desc.set_vertex_function(Some(&vs));
    desc.set_fragment_function(Some(&fs));
    desc.set_vertex_descriptor(Some(vdesc));

    let color = desc
        .color_attachments()
        .object_at(0)
        .expect("color attachment 0");
    color.set_pixel_format(pixel_format);
    color.set_blending_enabled(true);
    color.set_rgb_blend_operation(MTLBlendOperation::Add);
    color.set_alpha_blend_operation(MTLBlendOperation::Add);
    color.set_source_rgb_blend_factor(MTLBlendFactor::SourceAlpha);
    color.set_destination_rgb_blend_factor(MTLBlendFactor::OneMinusSourceAlpha);
    color.set_source_alpha_blend_factor(MTLBlendFactor::One);
    color.set_destination_alpha_blend_factor(MTLBlendFactor::OneMinusSourceAlpha);

    device
        .new_render_pipeline_state(&desc)
        .map_err(|e| format!("{label} creation failed: {e}"))
}

pub(super) fn alloc_plane(device: &Device, width: u32, height: u32, format: MTLPixelFormat) -> Texture {
    let desc = TextureDescriptor::new();
    desc.set_pixel_format(format);
    desc.set_width(u64::from(width.max(1)));
    desc.set_height(u64::from(height.max(1)));
    desc.set_usage(MTLTextureUsage::ShaderRead);
    device.new_texture(&desc)
}

pub(super) fn valid_plane(data: &[u8], stride: u32, min_row: u32, rows: u32) -> bool {
    min_row > 0
        && rows > 0
        && stride >= min_row
        && data.len() >= (stride as usize).saturating_mul(rows as usize)
}

pub(super) fn upload_region(tex: &Texture, width: u32, height: u32, data: &[u8], stride: u32) {
    let region = MTLRegion {
        origin: MTLOrigin { x: 0, y: 0, z: 0 },
        size: MTLSize {
            width: u64::from(width),
            height: u64::from(height),
            depth: 1,
        },
    };
    tex.replace_region(region, 0, data.as_ptr().cast(), u64::from(stride));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msl_video_pipeline_compiles_and_pool_reuses_textures() {
        let device = Device::system_default().expect("Metal device");
        let pipeline = MetalVideoPipeline::new(&device, MTLPixelFormat::BGRA8Unorm_sRGB)
            .expect("compile MSL video pipeline");
        assert_eq!(pipeline.nv12_state.label(), "astra-metal-video-nv12");
        assert_eq!(pipeline.i420_state.label(), "astra-metal-video-i420");
        assert_eq!(pipeline.rgba_state.label(), "astra-metal-video-rgba");

        let mut pool = MetalVideoTexturePool::new();
        let y = vec![128u8; 64 * 32];
        let uv = vec![128u8; 64 * 16];
        assert!(pool.upload_nv12(&device, 1, 64, 32, &y, 64, &uv, 64));
        assert!(pool.upload_nv12(&device, 1, 64, 32, &y, 64, &uv, 64));
        assert_eq!(pool.stats(), (1, 1));

        let u = vec![128u8; 32 * 16];
        let v = vec![128u8; 32 * 16];
        assert!(pool.upload_i420(&device, 2, 64, 32, &y, 64, &u, 32, &v, 32));
        assert_eq!(pool.stats(), (2, 1));
        assert!(pool.remove(1));
    }

    #[test]
    fn bind_iosurface_rejects_null_pointer_safely() {
        let device = Device::system_default().expect("Metal device");
        let desc = CvPixelBufferPlaneDesc::nv12_planes(1920, 1080).0;
        let err = unsafe {
            bind_iosurface_plane(&device, std::ptr::null_mut(), desc, MTLPixelFormat::R8Unorm)
        };
        assert!(err.is_err());
    }
}
