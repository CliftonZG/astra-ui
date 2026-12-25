//! Direct native Metal instanced rounded linear-gradient pipeline (`shaders/gradient.metal`).

/// Instanced gradient layout matching `shaders/gradient.metal` (64 bytes/quad vs 384 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetalGradientVertex {
    /// `[x0, y0, x1, y1]` in clip-space NDC (top-left to bottom-right).
    pub rect_ndc: [f32; 4],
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
        Device, MTLBlendFactor, MTLBlendOperation, MTLPixelFormat, MTLVertexFormat,
        MTLVertexStepFunction, RenderPipelineDescriptor, RenderPipelineState, VertexDescriptor,
    };

    const GRAD_MSL: &str = include_str!("../shaders/gradient.metal");

    /// Compiled native Metal instanced SDF rounded linear-gradient pipeline.
    pub struct GradientPipeline {
        pub state: RenderPipelineState,
    }

    impl GradientPipeline {
        /// Loads `gradient` from the AOT `.metallib` (or compiles `shaders/gradient.metal` as fallback).
        pub fn new(device: &Device, pixel_format: MTLPixelFormat) -> Result<Self, String> {
            let library = super::super::library::native::load_shader_library(device, GRAD_MSL, "gradient")?;
            let vs = library
                .get_function("vs_grad", None)
                .map_err(|e| format!("missing vs_grad: {e}"))?;
            let fs = library
                .get_function("fs_grad", None)
                .map_err(|e| format!("missing fs_grad: {e}"))?;

            let vdesc = VertexDescriptor::new();
            let attrs = vdesc.attributes();
            let set_attr = |idx: u64, fmt: MTLVertexFormat, offset: u64| {
                let a = attrs.object_at(idx).expect("gradient instance attr slot");
                a.set_format(fmt);
                a.set_offset(offset);
                a.set_buffer_index(0);
            };
            set_attr(0, MTLVertexFormat::Float4, 0);
            set_attr(1, MTLVertexFormat::Float4, 16);
            set_attr(2, MTLVertexFormat::Float4, 32);
            set_attr(3, MTLVertexFormat::Float2, 48);
            set_attr(4, MTLVertexFormat::Float2, 56);

            let layout = vdesc
                .layouts()
                .object_at(0)
                .expect("gradient instance layout 0");
            layout.set_stride(std::mem::size_of::<MetalGradientVertex>() as u64);
            layout.set_step_function(MTLVertexStepFunction::PerInstance);
            layout.set_step_rate(1);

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
            assert_eq!(std::mem::size_of::<MetalGradientVertex>(), 64);
            let device = Device::system_default().expect("Metal device");
            let pipeline = GradientPipeline::new(&device, MTLPixelFormat::BGRA8Unorm_sRGB)
                .expect("compile MSL gradient pipeline");
            assert_eq!(pipeline.state.label(), "astra-metal-gradient-pipeline");
        }
    }
}
