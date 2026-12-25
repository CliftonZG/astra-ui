//! Direct native Metal instanced SDF rounded-image pipeline (`shaders/rounded_image.metal`).

/// Instanced rounded-image layout matching `shaders/rounded_image.metal` (44 bytes vs 312 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetalImageVertex {
    /// `[x0, y0, x1, y1]` in clip-space NDC (top-left to bottom-right).
    pub rect_ndc: [f32; 4],
    pub tint: [f32; 4],
    pub half_size: [f32; 2],
    pub radius: f32,
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use super::MetalImageVertex;
    use metal::{
        Device, MTLBlendFactor, MTLBlendOperation, MTLPixelFormat, MTLSamplerAddressMode,
        MTLSamplerMinMagFilter, MTLVertexFormat, MTLVertexStepFunction, RenderPipelineDescriptor,
        RenderPipelineState, SamplerDescriptor, SamplerState, VertexDescriptor,
    };

    const IMG_MSL: &str = include_str!("../shaders/rounded_image.metal");

    /// Compiled native Metal instanced SDF rounded-image pipeline state with linear clamping sampler.
    pub struct ImagePipeline {
        pub state: RenderPipelineState,
        pub sampler: SamplerState,
    }

    impl ImagePipeline {
        /// Loads `rounded_image` from the AOT `.metallib` (or compiles MSL as fallback).
        pub fn new(device: &Device, pixel_format: MTLPixelFormat) -> Result<Self, String> {
            let library = super::super::library::native::load_shader_library(device, IMG_MSL, "rounded_image")?;
            let vs = library
                .get_function("vs_image", None)
                .map_err(|e| format!("missing vs_image: {e}"))?;
            let fs = library
                .get_function("fs_image", None)
                .map_err(|e| format!("missing fs_image: {e}"))?;

            let vdesc = VertexDescriptor::new();
            let attrs = vdesc.attributes();
            let set_attr = |idx: u64, fmt: MTLVertexFormat, offset: u64| {
                let a = attrs.object_at(idx).expect("image instance attr slot");
                a.set_format(fmt);
                a.set_offset(offset);
                a.set_buffer_index(0);
            };
            set_attr(0, MTLVertexFormat::Float4, 0);
            set_attr(1, MTLVertexFormat::Float4, 16);
            set_attr(2, MTLVertexFormat::Float2, 32);
            set_attr(3, MTLVertexFormat::Float, 40);

            let layout = vdesc.layouts().object_at(0).expect("image instance layout 0");
            layout.set_stride(std::mem::size_of::<MetalImageVertex>() as u64);
            layout.set_step_function(MTLVertexStepFunction::PerInstance);
            layout.set_step_rate(1);

            let desc = RenderPipelineDescriptor::new();
            desc.set_label("astra-metal-image-pipeline");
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
                .map_err(|e| format!("image pipeline state creation failed: {e}"))?;

            let samp = SamplerDescriptor::new();
            samp.set_min_filter(MTLSamplerMinMagFilter::Linear);
            samp.set_mag_filter(MTLSamplerMinMagFilter::Linear);
            samp.set_address_mode_s(MTLSamplerAddressMode::ClampToEdge);
            samp.set_address_mode_t(MTLSamplerAddressMode::ClampToEdge);
            let sampler = device.new_sampler(&samp);

            Ok(Self { state, sampler })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn msl_image_pipeline_compiles_on_native_metal() {
            assert_eq!(std::mem::size_of::<MetalImageVertex>(), 44);
            let device = Device::system_default().expect("Metal device");
            let pipeline = ImagePipeline::new(&device, MTLPixelFormat::BGRA8Unorm_sRGB)
                .expect("compile MSL image pipeline");
            assert_eq!(pipeline.state.label(), "astra-metal-image-pipeline");
        }
    }
}
