//! Direct native Metal rounded linear-gradient pipeline (`shaders/gradient.metal`).

/// Interleaved vertex layout matching `shaders/gradient.metal`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetalGradientVertex {
    pub pos: [f32; 2],
    pub local_uv: [f32; 2],
    pub start_color: [f32; 4],
    pub end_color: [f32; 4],
    pub half_size: [f32; 2],
    /// `[radius, angle_radians]`
    pub params: [f32; 2],
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use super::MetalGradientVertex;
    use metal::{
        CompileOptions, Device, MTLBlendFactor, MTLBlendOperation, MTLPixelFormat, MTLVertexFormat,
        RenderPipelineDescriptor, RenderPipelineState, VertexDescriptor,
    };

    const GRAD_MSL: &str = include_str!("../shaders/gradient.metal");

    /// Compiled native Metal SDF rounded linear-gradient pipeline.
    pub struct GradientPipeline {
        pub state: RenderPipelineState,
    }

    impl GradientPipeline {
        /// Compiles `shaders/gradient.metal` directly on `device`.
        pub fn new(device: &Device, pixel_format: MTLPixelFormat) -> Result<Self, String> {
            let options = CompileOptions::new();
            let library = device
                .new_library_with_source(GRAD_MSL, &options)
                .map_err(|e| format!("MSL gradient compile failed: {e}"))?;
            let vs = library
                .get_function("vs_grad", None)
                .map_err(|e| format!("missing vs_grad: {e}"))?;
            let fs = library
                .get_function("fs_grad", None)
                .map_err(|e| format!("missing fs_grad: {e}"))?;

            let vdesc = VertexDescriptor::new();
            let attrs = vdesc.attributes();
            let set_attr = |idx: u64, fmt: MTLVertexFormat, offset: u64| {
                let a = attrs.object_at(idx).expect("gradient vertex attr slot");
                a.set_format(fmt);
                a.set_offset(offset);
                a.set_buffer_index(0);
            };
            set_attr(0, MTLVertexFormat::Float2, 0);
            set_attr(1, MTLVertexFormat::Float2, 8);
            set_attr(2, MTLVertexFormat::Float4, 16);
            set_attr(3, MTLVertexFormat::Float4, 32);
            set_attr(4, MTLVertexFormat::Float2, 48);
            set_attr(5, MTLVertexFormat::Float2, 56);

            let layout = vdesc
                .layouts()
                .object_at(0)
                .expect("gradient vertex layout 0");
            layout.set_stride(std::mem::size_of::<MetalGradientVertex>() as u64);

            let desc = RenderPipelineDescriptor::new();
            desc.set_label("astra-metal-gradient-pipeline");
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
                .map_err(|e| format!("gradient pipeline state creation failed: {e}"))?;
            Ok(Self { state })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn msl_gradient_pipeline_compiles_on_native_metal() {
            let device = Device::system_default().expect("Metal device");
            let pipeline = GradientPipeline::new(&device, MTLPixelFormat::BGRA8Unorm_sRGB)
                .expect("compile MSL gradient pipeline");
            assert_eq!(pipeline.state.label(), "astra-metal-gradient-pipeline");
        }
    }
}
