//! Direct native Metal Dual Kawase blur pyramid + Frosted & Apple Liquid Glass pipeline.

use astra_render::Rect;

/// Instanced Frosted / Liquid Glass layout matching `shaders/glass.metal` (88 bytes vs 480 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetalGlassVertex {
    /// `[x0, y0, x1, y1]` in clip-space NDC (top-left to bottom-right).
    pub rect_ndc: [f32; 4],
    /// `[su0, sv0, su1, sv1]` screen-space backdrop UV rect (`0..=1`).
    pub screen_uv_rect: [f32; 4],
    pub tint: [f32; 4],
    pub rect_half_size: [f32; 2],
    /// `(radius, refraction, dispersion, rim_light)`
    pub params0: [f32; 4],
    /// `(thickness, saturation, mode [0=frosted, 1=liquid], physical blur radius)`
    pub params1: [f32; 4],
}

/// Appends 1 instanced descriptor for a rounded Frosted / Liquid Glass panel.
pub fn push_metal_glass_quad(
    out: &mut Vec<MetalGlassVertex>,
    rect: Rect,
    viewport: (f32, f32),
    tint: [f32; 4],
    params0: [f32; 4],
    params1: [f32; 4],
) {
    let vw = viewport.0.max(1.0);
    let vh = viewport.1.max(1.0);
    let x0 = rect.x / vw * 2.0 - 1.0;
    let x1 = (rect.x + rect.width) / vw * 2.0 - 1.0;
    let y0 = 1.0 - rect.y / vh * 2.0;
    let y1 = 1.0 - (rect.y + rect.height) / vh * 2.0;
    let su0 = rect.x / vw;
    let su1 = (rect.x + rect.width) / vw;
    let sv0 = rect.y / vh;
    let sv1 = (rect.y + rect.height) / vh;
    out.push(MetalGlassVertex {
        rect_ndc: [x0, y0, x1, y1],
        screen_uv_rect: [su0, sv0, su1, sv1],
        tint,
        rect_half_size: [rect.width * 0.5, rect.height * 0.5],
        params0,
        params1,
    });
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use super::MetalGlassVertex;
    use crate::encoders::draw::native::MetalBufferRing;
    use metal::{
        CommandBufferRef, Device, Heap, HeapDescriptor, MTLBlendFactor, MTLBlendOperation,
        MTLHazardTrackingMode, MTLHeapType, MTLLoadAction, MTLPixelFormat, MTLPrimitiveType,
        MTLSamplerAddressMode, MTLSamplerMinMagFilter, MTLStorageMode, MTLStoreAction,
        MTLTextureUsage, MTLVertexFormat, MTLVertexStepFunction, RenderCommandEncoderRef,
        RenderPassDescriptor, RenderPipelineDescriptor, RenderPipelineState, SamplerDescriptor,
        SamplerState, Texture, TextureDescriptor, VertexDescriptor,
    };

    const KAWASE_MSL: &str = include_str!("../shaders/kawase.metal");
    const GLASS_MSL: &str = include_str!("../shaders/glass.metal");

    struct BlurPyramid {
        /// Backing private heap keeping all 4 Kawase mip textures in a single driver allocation.
        #[allow(dead_code)]
        heap: Option<Heap>,
        levels: [Texture; 4],
    }

    /// Native Metal Dual Kawase blur pyramid, Liquid Glass compositor, and fullscreen layer blit.
    pub struct GlassPipeline {
        down_state: RenderPipelineState,
        up_state: RenderPipelineState,
        blit_state: RenderPipelineState,
        glass_state: RenderPipelineState,
        linear_sampler: SamplerState,
        nearest_sampler: SamplerState,
        pyramid: Option<BlurPyramid>,
        format: MTLPixelFormat,
        size: (u32, u32),
        blur_dirty: bool,
        pub blur_rebuilds: u64,
    }

    impl GlassPipeline {
        /// Loads `kawase` and `glass` from the AOT `.metallib` (or compiles MSL as fallback).
        pub fn new(device: &Device, format: MTLPixelFormat) -> Result<Self, String> {
            let kawase_lib = super::super::library::native::load_shader_library(device, KAWASE_MSL, "kawase")?;
            let vs_k = kawase_lib
                .get_function("vs_kawase", None)
                .map_err(|e| format!("missing vs_kawase: {e}"))?;
            let fs_down = kawase_lib
                .get_function("fs_down", None)
                .map_err(|e| format!("missing fs_down: {e}"))?;
            let fs_up = kawase_lib
                .get_function("fs_up", None)
                .map_err(|e| format!("missing fs_up: {e}"))?;
            let fs_blit = kawase_lib
                .get_function("fs_blit", None)
                .map_err(|e| format!("missing fs_blit: {e}"))?;

            let mk_fs = |label, fs: &metal::FunctionRef| -> Result<RenderPipelineState, String> {
                let d = RenderPipelineDescriptor::new();
                d.set_label(label);
                d.set_vertex_function(Some(&vs_k));
                d.set_fragment_function(Some(fs));
                let att = d.color_attachments().object_at(0).expect("attachment 0");
                att.set_pixel_format(format);
                att.set_blending_enabled(false);
                device
                    .new_render_pipeline_state(&d)
                    .map_err(|e| format!("{label} pipeline failed: {e}"))
            };
            let down_state = mk_fs("astra-metal-kawase-down", &fs_down)?;
            let up_state = mk_fs("astra-metal-kawase-up", &fs_up)?;
            let blit_state = mk_fs("astra-metal-layer-blit", &fs_blit)?;

            let glass_lib = super::super::library::native::load_shader_library(device, GLASS_MSL, "glass")?;
            let vs_g = glass_lib
                .get_function("vs_glass", None)
                .map_err(|e| format!("missing vs_glass: {e}"))?;
            let fs_g = glass_lib
                .get_function("fs_glass", None)
                .map_err(|e| format!("missing fs_glass: {e}"))?;

            let vdesc = VertexDescriptor::new();
            let attrs = vdesc.attributes();
            let set_attr = |idx: u64, fmt: MTLVertexFormat, offset: u64| {
                let a = attrs.object_at(idx).expect("glass attr");
                a.set_format(fmt);
                a.set_offset(offset);
                a.set_buffer_index(0);
            };
            set_attr(0, MTLVertexFormat::Float4, 0);
            set_attr(1, MTLVertexFormat::Float4, 16);
            set_attr(2, MTLVertexFormat::Float4, 32);
            set_attr(3, MTLVertexFormat::Float2, 48);
            set_attr(4, MTLVertexFormat::Float4, 56);
            set_attr(5, MTLVertexFormat::Float4, 72);
            let layout = vdesc.layouts().object_at(0).expect("glass layout 0");
            layout.set_stride(std::mem::size_of::<MetalGlassVertex>() as u64);
            layout.set_step_function(MTLVertexStepFunction::PerInstance);
            layout.set_step_rate(1);

            let gd = RenderPipelineDescriptor::new();
            gd.set_label("astra-metal-glass-pipeline");
            gd.set_vertex_function(Some(&vs_g));
            gd.set_fragment_function(Some(&fs_g));
            gd.set_vertex_descriptor(Some(vdesc));
            let gatt = gd.color_attachments().object_at(0).expect("attachment 0");
            gatt.set_pixel_format(format);
            gatt.set_blending_enabled(true);
            gatt.set_rgb_blend_operation(MTLBlendOperation::Add);
            gatt.set_alpha_blend_operation(MTLBlendOperation::Add);
            gatt.set_source_rgb_blend_factor(MTLBlendFactor::SourceAlpha);
            gatt.set_destination_rgb_blend_factor(MTLBlendFactor::OneMinusSourceAlpha);
            gatt.set_source_alpha_blend_factor(MTLBlendFactor::One);
            gatt.set_destination_alpha_blend_factor(MTLBlendFactor::OneMinusSourceAlpha);
            let glass_state = device
                .new_render_pipeline_state(&gd)
                .map_err(|e| format!("glass pipeline failed: {e}"))?;

            let mk_samp = |filter: MTLSamplerMinMagFilter| {
                let s = SamplerDescriptor::new();
                s.set_min_filter(filter);
                s.set_mag_filter(filter);
                s.set_address_mode_s(MTLSamplerAddressMode::ClampToEdge);
                s.set_address_mode_t(MTLSamplerAddressMode::ClampToEdge);
                device.new_sampler(&s)
            };

            Ok(Self {
                down_state,
                up_state,
                blit_state,
                glass_state,
                linear_sampler: mk_samp(MTLSamplerMinMagFilter::Linear),
                nearest_sampler: mk_samp(MTLSamplerMinMagFilter::Nearest),
                pyramid: None,
                format,
                size: (0, 0),
                blur_dirty: true,
                blur_rebuilds: 0,
            })
        }

        pub fn mark_blur_dirty(&mut self) {
            self.blur_dirty = true;
        }

        pub fn drop_pyramid(&mut self) {
            self.pyramid = None;
            self.blur_dirty = true;
        }

        pub fn resize(&mut self, width: u32, height: u32) {
            self.size = (width, height);
            self.pyramid = None;
            self.blur_dirty = true;
        }

        /// Rebuilds the cached 4-level Dual Kawase blur pyramid only when `backdrop` changed.
        pub fn rebuild_blur_if_needed(
            &mut self,
            device: &Device,
            cmd: &CommandBufferRef,
            backdrop: &Texture,
            width: u32,
            height: u32,
        ) {
            if !self.blur_dirty && self.pyramid.is_some() && self.size == (width, height) {
                return;
            }
            if self.pyramid.is_none() || self.size != (width, height) {
                self.size = (width, height);
                self.pyramid = Some(create_pyramid(device, self.format, width, height));
            }
            let Some(BlurPyramid {
                levels: [half, quarter, eighth, sixteenth],
                ..
            }) = self.pyramid.as_ref()
            else {
                return;
            };
            let passes: [(&Texture, &Texture, u32, &RenderPipelineState); 7] = [
                (backdrop, half, 1, &self.down_state),
                (half, quarter, 2, &self.down_state),
                (quarter, half, 4, &self.up_state),
                (quarter, eighth, 4, &self.down_state),
                (eighth, sixteenth, 8, &self.down_state),
                (sixteenth, eighth, 16, &self.up_state),
                (eighth, quarter, 8, &self.up_state),
            ];
            for (src, dst, div, state) in passes {
                let offset = [
                    1.0 / (width / div).max(1) as f32,
                    1.0 / (height / div).max(1) as f32,
                    0.0_f32,
                    0.0_f32,
                ];
                let pass = RenderPassDescriptor::new();
                let att = pass.color_attachments().object_at(0).expect("attachment 0");
                att.set_texture(Some(dst));
                att.set_load_action(MTLLoadAction::DontCare);
                att.set_store_action(MTLStoreAction::Store);
                let enc = cmd.new_render_command_encoder(pass);
                enc.set_render_pipeline_state(state);
                enc.set_fragment_texture(0, Some(src));
                enc.set_fragment_sampler_state(0, Some(&self.linear_sampler));
                enc.set_fragment_bytes(
                    0,
                    std::mem::size_of_val(&offset) as u64,
                    offset.as_ptr().cast(),
                );
                enc.draw_primitives(MTLPrimitiveType::Triangle, 0, 3);
                enc.end_encoding();
            }
            self.blur_dirty = false;
            self.blur_rebuilds += 1;
        }

        /// Encodes Frosted / Liquid Glass quads onto the active render encoder.
        pub fn encode_glass_draw(
            &self,
            device: &Device,
            encoder: &RenderCommandEncoderRef,
            backdrop: &Texture,
            ring: &mut MetalBufferRing,
            vertices: &[MetalGlassVertex],
            uv_scale: [f32; 2],
        ) {
            let (Some(pyramid), false) = (self.pyramid.as_ref(), vertices.is_empty()) else {
                return;
            };
            let scale_vec = [uv_scale[0], uv_scale[1], 0.0_f32, 0.0_f32];
            let (buffer, offset) = ring.upload(device, vertices);
            encoder.set_render_pipeline_state(&self.glass_state);
            encoder.set_vertex_buffer(0, Some(buffer), offset);
            encoder.set_fragment_texture(0, Some(backdrop));
            encoder.set_fragment_texture(1, Some(&pyramid.levels[1]));
            encoder.set_fragment_texture(2, Some(&pyramid.levels[0]));
            encoder.set_fragment_sampler_state(0, Some(&self.linear_sampler));
            encoder.set_fragment_bytes(
                0,
                std::mem::size_of_val(&scale_vec) as u64,
                scale_vec.as_ptr().cast(),
            );
            encoder.draw_primitives_instanced(
                MTLPrimitiveType::TriangleStrip,
                0,
                4,
                vertices.len() as u64,
            );
        }

        /// Blits `composed` texture to the current swapchain render encoder with UV scaling.
        pub fn encode_blit(
            &self,
            encoder: &RenderCommandEncoderRef,
            composed: &Texture,
            uv_scale: [f32; 2],
        ) {
            let scale_vec = [uv_scale[0], uv_scale[1], 0.0_f32, 0.0_f32];
            encoder.set_render_pipeline_state(&self.blit_state);
            encoder.set_fragment_texture(0, Some(composed));
            encoder.set_fragment_sampler_state(0, Some(&self.nearest_sampler));
            encoder.set_fragment_bytes(
                0,
                std::mem::size_of_val(&scale_vec) as u64,
                scale_vec.as_ptr().cast(),
            );
            encoder.draw_primitives(MTLPrimitiveType::Triangle, 0, 3);
        }
    }

    fn create_pyramid(device: &Device, format: MTLPixelFormat, w: u32, h: u32) -> BlurPyramid {
        let descs: [TextureDescriptor; 4] = std::array::from_fn(|i| {
            let desc = TextureDescriptor::new();
            desc.set_pixel_format(format);
            desc.set_width(u64::from((w >> (i + 1)).max(1)));
            desc.set_height(u64::from((h >> (i + 1)).max(1)));
            desc.set_storage_mode(MTLStorageMode::Private);
            desc.set_usage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
            desc
        });

        // Compute aligned placement offsets inside one Private MTLHeap to avoid 4 separate
        // driver sub-allocations for the Kawase mip chain.
        let mut offsets = [0u64; 4];
        let mut total_size = 0u64;
        for (i, desc) in descs.iter().enumerate() {
            let sa = device.heap_texture_size_and_align(desc);
            let align = sa.align.max(1);
            let aligned = total_size.div_ceil(align) * align;
            offsets[i] = aligned;
            total_size = aligned + sa.size;
        }

        let heap_desc = HeapDescriptor::new();
        heap_desc.set_storage_mode(MTLStorageMode::Private);
        heap_desc.set_heap_type(MTLHeapType::Placement);
        heap_desc.set_hazard_tracking_mode(MTLHazardTrackingMode::Tracked);
        heap_desc.set_size(total_size.max(1));
        let heap = device.new_heap(&heap_desc);

        let mut placed = Vec::with_capacity(4);
        let mut all_placed = true;
        for (desc, offset) in descs.iter().zip(offsets) {
            if let Some(tex) = heap.new_texture_with_offset(desc, offset) {
                placed.push(tex);
            } else {
                all_placed = false;
                break;
            }
        }
        if all_placed && placed.len() == 4 {
            let levels: [Texture; 4] = placed.try_into().expect("4 pyramid levels");
            return BlurPyramid {
                heap: Some(heap),
                levels,
            };
        }

        // Fallback if the device/driver refuses heap placement for this format.
        let levels = std::array::from_fn(|i| device.new_texture(&descs[i]));
        BlurPyramid { heap: None, levels }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn msl_glass_and_kawase_pipelines_compile_on_native_metal() {
            assert_eq!(std::mem::size_of::<MetalGlassVertex>(), 88);
            let device = Device::system_default().expect("Metal device");
            let mut pipe = GlassPipeline::new(&device, MTLPixelFormat::BGRA8Unorm_sRGB)
                .expect("compile MSL glass + kawase pipelines");
            let pyramid = create_pyramid(&device, MTLPixelFormat::BGRA8Unorm_sRGB, 640, 480);
            assert!(pyramid.heap.is_some(), "Kawase pyramid should live inside a single MTLHeap");
            let heap = pyramid.heap.as_ref().unwrap();
            assert!(
                heap.size() > 0 && heap.current_allocated_size() > 0,
                "expected non-zero MTLHeap backing allocation (size={}, alloc={})",
                heap.size(),
                heap.current_allocated_size()
            );
            assert_eq!(pyramid.levels[0].width(), 320);
            assert_eq!(pyramid.levels[3].width(), 40);

            // Execute one real Kawase blur rebuild on the heap-backed pyramid.
            let bdesc = TextureDescriptor::new();
            bdesc.set_pixel_format(MTLPixelFormat::BGRA8Unorm_sRGB);
            bdesc.set_width(640);
            bdesc.set_height(480);
            bdesc.set_storage_mode(MTLStorageMode::Private);
            bdesc.set_usage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
            let backdrop = device.new_texture(&bdesc);
            let queue = device.new_command_queue();
            let cmd = queue.new_command_buffer();
            pipe.rebuild_blur_if_needed(&device, cmd, &backdrop, 640, 480);
            cmd.commit();
            cmd.wait_until_completed();
            assert_eq!(pipe.blur_rebuilds, 1);
            assert_eq!(cmd.status(), metal::MTLCommandBufferStatus::Completed);

            pipe.resize(640, 480);
            pipe.drop_pyramid();
            assert!(pipe.pyramid.is_none());
        }
    }
}
