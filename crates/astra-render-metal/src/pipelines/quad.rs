//! Direct Metal Shading Language (MSL) SDF rounded-quad pipeline.
//!
//! Compiles `shaders/quad.metal` straight through `MTLDevice::new_library_with_source`
//! — zero `naga`, zero `wgpu`, zero WGSL translation overhead.

/// Legacy interleaved vertex layout retained for arbitrary polygon helpers (`vector_path`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetalQuadVertex {
    /// Clip-space NDC position (`-1..=1`).
    pub pos: [f32; 2],
    /// Local UV inside the quad (`0..=1`).
    pub local_uv: [f32; 2],
    /// Linear RGBA color.
    pub color: [f32; 4],
    /// Half-width and half-height in logical/physical pixels for SDF rounding.
    pub half_size: [f32; 2],
    /// Corner radius in the same units as `half_size`.
    pub radius: f32,
    /// When `> 0.0`, draws an SDF rounded border ring of this thickness instead of a solid fill.
    pub border_width: f32,
}

/// Instanced quad layout matching `shaders/quad.metal` (64 bytes/quad vs 288 bytes previously).
///
/// Stores a 2D affine basis (`center_ndc`, `axis_x_ndc`, `axis_y_ndc`) so a single instanced
/// draw covers both axis-aligned UI rects and arbitrary rotated SDF capsules/lines/beziers.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetalQuadInstance {
    /// Quad center in clip-space NDC (`-1..=1`).
    pub center_ndc: [f32; 2],
    /// Half-width basis vector in NDC.
    pub axis_x_ndc: [f32; 2],
    /// Half-height basis vector in NDC (negative Y for top-to-bottom axis-aligned rects).
    pub axis_y_ndc: [f32; 2],
    /// Half UV span around `(0.5, 0.5)` (`[0.5, 0.5]` for normal rects; larger for AA-padded capsules).
    pub uv_pad: [f32; 2],
    /// Linear RGBA color.
    pub color: [f32; 4],
    /// Half-width and half-height in logical/physical pixels for SDF rounding.
    pub half_size: [f32; 2],
    /// Corner radius in the same units as `half_size`.
    pub radius: f32,
    /// When `> 0.0`, draws an SDF rounded border ring of this thickness instead of a solid fill.
    pub border_width: f32,
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use super::MetalQuadInstance;
    use metal::{
        Device, MTLBlendFactor, MTLBlendOperation, MTLPixelFormat, MTLVertexFormat,
        MTLVertexStepFunction, RenderPipelineDescriptor, RenderPipelineState, VertexDescriptor,
    };

    const QUAD_MSL: &str = include_str!("../shaders/quad.metal");

    /// Compiled native Metal instanced SDF rounded-quad pipeline state.
    pub struct QuadPipeline {
        pub state: RenderPipelineState,
    }

    impl QuadPipeline {
        /// Loads `quad` from the AOT `.metallib` (or compiles `shaders/quad.metal` as fallback).
        pub fn new(device: &Device, pixel_format: MTLPixelFormat) -> Result<Self, String> {
            let library = super::super::library::native::load_shader_library(device, QUAD_MSL, "quad")?;
            let vs = library
                .get_function("vs_quad", None)
                .map_err(|e| format!("missing vs_quad: {e}"))?;
            let fs = library
                .get_function("fs_quad", None)
                .map_err(|e| format!("missing fs_quad: {e}"))?;

            let vdesc = VertexDescriptor::new();
            let attrs = vdesc.attributes();
            let set_attr = |idx: u64, fmt: MTLVertexFormat, offset: u64| {
                let a = attrs.object_at(idx).expect("quad attr slot");
                a.set_format(fmt);
                a.set_offset(offset);
                a.set_buffer_index(0);
            };
            set_attr(0, MTLVertexFormat::Float2, 0);
            set_attr(1, MTLVertexFormat::Float2, 8);
            set_attr(2, MTLVertexFormat::Float2, 16);
            set_attr(3, MTLVertexFormat::Float2, 24);
            set_attr(4, MTLVertexFormat::Float4, 32);
            set_attr(5, MTLVertexFormat::Float2, 48);
            set_attr(6, MTLVertexFormat::Float, 56);
            set_attr(7, MTLVertexFormat::Float, 60);

            let layout = vdesc.layouts().object_at(0).expect("quad instance layout 0");
            layout.set_stride(std::mem::size_of::<MetalQuadInstance>() as u64);
            layout.set_step_function(MTLVertexStepFunction::PerInstance);
            layout.set_step_rate(1);

            let desc = RenderPipelineDescriptor::new();
            desc.set_label("astra-metal-quad-pipeline");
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
                .map_err(|e| format!("pipeline state creation failed: {e}"))?;
            Ok(Self { state })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn msl_quad_pipeline_compiles_on_native_metal_device() {
            assert_eq!(std::mem::size_of::<MetalQuadInstance>(), 64);
            let device = Device::system_default().expect("Metal device");
            let pipeline = QuadPipeline::new(&device, MTLPixelFormat::BGRA8Unorm_sRGB)
                .expect("compile MSL quad pipeline");
            assert_eq!(pipeline.state.label(), "astra-metal-quad-pipeline");
        }
    }
}
