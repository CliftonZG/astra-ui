//! Direct native Metal instanced glyph-atlas text pipeline (`shaders/text.metal`).

/// Instanced glyph layout matching `shaders/text.metal` (64 bytes/glyph).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetalTextVertex {
    /// `[x0, y0, x1, y1]` in clip-space NDC (top-left to bottom-right).
    pub rect_ndc: [f32; 4],
    /// `[u0, v0, u1, v1]` normalized glyph atlas UV rect (`0..=1`).
    pub uv_rect: [f32; 4],
    /// Linear RGBA tint color.
    pub color: [f32; 4],
    /// Optional rotation `[theta_rad, pivot_x_ndc, pivot_y_ndc, aspect_w_over_h]`.
    pub rot_xform: [f32; 4],
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use super::MetalTextVertex;
    use metal::{
        Device, MTLBlendFactor, MTLBlendOperation, MTLPixelFormat, MTLSamplerAddressMode,
        MTLSamplerMinMagFilter, MTLTextureUsage, MTLVertexFormat, MTLVertexStepFunction,
        RenderPipelineDescriptor, RenderPipelineState, SamplerDescriptor, SamplerState, Texture,
        TextureDescriptor, VertexDescriptor,
    };

    const TEXT_MSL: &str = include_str!("../shaders/text.metal");

    /// Compiled native Metal instanced glyph-atlas text pipeline with linear sampler.
    pub struct TextPipeline {
        pub state: RenderPipelineState,
        pub sampler: SamplerState,
    }

    impl TextPipeline {
        /// Loads `text` from the AOT `.metallib` (or compiles `shaders/text.metal` as fallback).
        pub fn new(device: &Device, pixel_format: MTLPixelFormat) -> Result<Self, String> {
            let library = super::super::library::native::load_shader_library(device, TEXT_MSL, "text")?;
            let vs = library
                .get_function("vs_text", None)
                .map_err(|e| format!("missing vs_text: {e}"))?;
            let fs = library
                .get_function("fs_text", None)
                .map_err(|e| format!("missing fs_text: {e}"))?;

            let vdesc = VertexDescriptor::new();
            let attrs = vdesc.attributes();
            let set_attr = |idx: u64, fmt: MTLVertexFormat, offset: u64| {
                let a = attrs.object_at(idx).expect("text instance attr slot");
                a.set_format(fmt);
                a.set_offset(offset);
                a.set_buffer_index(0);
            };
            set_attr(0, MTLVertexFormat::Float4, 0);
            set_attr(1, MTLVertexFormat::Float4, 16);
            set_attr(2, MTLVertexFormat::Float4, 32);
            set_attr(3, MTLVertexFormat::Float4, 48);

            let layout = vdesc.layouts().object_at(0).expect("text instance layout 0");
            layout.set_stride(std::mem::size_of::<MetalTextVertex>() as u64);
            layout.set_step_function(MTLVertexStepFunction::PerInstance);
            layout.set_step_rate(1);

            let desc = RenderPipelineDescriptor::new();
            desc.set_label("astra-metal-text-pipeline");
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

            let state = device
                .new_render_pipeline_state(&desc)
                .map_err(|e| format!("text pipeline state creation failed: {e}"))?;

            let sdesc = SamplerDescriptor::new();
            sdesc.set_min_filter(MTLSamplerMinMagFilter::Linear);
            sdesc.set_mag_filter(MTLSamplerMinMagFilter::Linear);
            sdesc.set_address_mode_s(MTLSamplerAddressMode::ClampToEdge);
            sdesc.set_address_mode_t(MTLSamplerAddressMode::ClampToEdge);
            let sampler = device.new_sampler(&sdesc);

            Ok(Self { state, sampler })
        }

        /// Allocates an `R8Unorm` glyph atlas texture directly on Metal (1 MiB for `1024x1024`).
        #[must_use]
        pub fn create_atlas_texture(device: &Device, width: u64, height: u64) -> Texture {
            let desc = TextureDescriptor::new();
            desc.set_pixel_format(MTLPixelFormat::R8Unorm);
            desc.set_width(width.max(1));
            desc.set_height(height.max(1));
            desc.set_usage(MTLTextureUsage::ShaderRead);
            device.new_texture(&desc)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn msl_text_pipeline_and_atlas_compile_on_native_metal() {
            assert_eq!(std::mem::size_of::<MetalTextVertex>(), 64);
            let device = Device::system_default().expect("Metal device");
            let pipeline = TextPipeline::new(&device, MTLPixelFormat::BGRA8Unorm_sRGB)
                .expect("compile MSL text pipeline");
            assert_eq!(pipeline.state.label(), "astra-metal-text-pipeline");

            let atlas = TextPipeline::create_atlas_texture(&device, 1024, 1024);
            assert_eq!(atlas.width(), 1024);
            assert_eq!(atlas.height(), 1024);
            assert_eq!(atlas.pixel_format(), MTLPixelFormat::R8Unorm);
        }
    }
}
