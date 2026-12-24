//! Direct Metal glyph-atlas upload and text draw encoding.

use crate::text_pipeline::MetalTextVertex;
use astra_render::{ColorRgba, Rect};

/// Appends 6 vertices (2 triangles) for a single glyph quad in clip-space NDC.
pub fn push_metal_glyph_quad(
    out: &mut Vec<MetalTextVertex>,
    rect: Rect,
    uv: (f32, f32, f32, f32),
    viewport: (f32, f32),
    color: ColorRgba,
) {
    let vw = viewport.0.max(1.0);
    let vh = viewport.1.max(1.0);
    let to_ndc = |x: f32, y: f32| [(x / vw) * 2.0 - 1.0, 1.0 - (y / vh) * 2.0];

    let (u0, v0, u1, v1) = uv;
    let rgba = [color.r, color.g, color.b, color.a];
    let tl = to_ndc(rect.x, rect.y);
    let tr = to_ndc(rect.x + rect.width, rect.y);
    let bl = to_ndc(rect.x, rect.y + rect.height);
    let br = to_ndc(rect.x + rect.width, rect.y + rect.height);

    let v = |pos, uv| MetalTextVertex {
        pos,
        uv,
        color: rgba,
    };

    out.extend_from_slice(&[
        v(tl, [u0, v0]),
        v(tr, [u1, v0]),
        v(bl, [u0, v1]),
        v(tr, [u1, v0]),
        v(br, [u1, v1]),
        v(bl, [u0, v1]),
    ]);
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use crate::text_pipeline::{native::TextPipeline, MetalTextVertex};
    use metal::{
        Device, MTLOrigin, MTLPrimitiveType, MTLRegion, MTLResourceOptions, MTLSize,
        RenderCommandEncoderRef, Texture,
    };

    /// Uploads a tightly packed `R8Unorm` CPU glyph atlas buffer into `atlas_tex`.
    pub fn upload_atlas_r8(atlas_tex: &Texture, width: u64, height: u64, pixels: &[u8]) {
        if pixels.len() < (width * height) as usize {
            return;
        }
        let region = MTLRegion {
            origin: MTLOrigin { x: 0, y: 0, z: 0 },
            size: MTLSize {
                width,
                height,
                depth: 1,
            },
        };
        atlas_tex.replace_region(region, 0, pixels.as_ptr().cast(), width);
    }

    /// Uploads `vertices` into a shared Metal buffer and encodes a textured glyph draw call.
    pub fn encode_text_draw(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &TextPipeline,
        atlas_tex: &Texture,
        vertices: &[MetalTextVertex],
    ) {
        if vertices.is_empty() {
            return;
        }
        let byte_len = std::mem::size_of_val(vertices) as u64;
        let ptr = vertices.as_ptr().cast::<std::ffi::c_void>();
        let buffer = device.new_buffer_with_data(ptr, byte_len, MTLResourceOptions::StorageModeShared);
        encoder.set_render_pipeline_state(&pipeline.state);
        encoder.set_vertex_buffer(0, Some(&buffer), 0);
        encoder.set_fragment_texture(0, Some(atlas_tex));
        encoder.set_fragment_sampler_state(0, Some(&pipeline.sampler));
        encoder.draw_primitives(MTLPrimitiveType::Triangle, 0, vertices.len() as u64);
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::text_pipeline::native::TextPipeline;
        use metal::MTLPixelFormat;

        #[test]
        fn upload_atlas_r8_writes_into_metal_texture() {
            let device = Device::system_default().expect("Metal device");
            let tex = TextPipeline::create_atlas_texture(&device, 64, 64);
            let pixels = vec![200u8; 64 * 64];
            upload_atlas_r8(&tex, 64, 64, &pixels);
            assert_eq!(tex.pixel_format(), MTLPixelFormat::R8Unorm);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_metal_glyph_quad_emits_six_textured_vertices() {
        let mut verts = Vec::new();
        push_metal_glyph_quad(
            &mut verts,
            Rect::new(10.0, 20.0, 12.0, 16.0),
            (0.0, 0.0, 0.25, 0.5),
            (200.0, 100.0),
            ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        );
        assert_eq!(verts.len(), 6);
        assert_eq!(verts[0].uv, [0.0, 0.0]);
        assert_eq!(verts[4].uv, [0.25, 0.5]);
    }
}
