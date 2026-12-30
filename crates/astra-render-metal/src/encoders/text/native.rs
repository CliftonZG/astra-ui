use super::build_scissored_text_batches;
use crate::pipelines::text::{native::TextPipeline, MetalTextVertex};
use crate::scissor::apply_scissor;
use astra_render::DisplayList;
use astra_text::{FontStyle, TextEngine};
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

/// Uploads only the minimal dirty bounding box of `text_engine.atlas()` to `atlas_tex`
/// (typically 1–2 KB instead of the full 1 MB atlas) and clears the dirty flag.
pub fn upload_atlas_r8_dirty(atlas_tex: &Texture, text_engine: &mut TextEngine) {
    let Some(rect) = text_engine.atlas().dirty_rect() else {
        return;
    };
    let atlas = text_engine.atlas();
    let w = atlas.width();
    let start = (rect.y as usize) * (w as usize) + (rect.x as usize);
    let pixels = atlas.pixels();
    if start >= pixels.len() {
        text_engine.atlas_mut().clear_dirty();
        return;
    }
    let region = MTLRegion {
        origin: MTLOrigin {
            x: u64::from(rect.x),
            y: u64::from(rect.y),
            z: 0,
        },
        size: MTLSize {
            width: u64::from(rect.width),
            height: u64::from(rect.height),
            depth: 1,
        },
    };
    atlas_tex.replace_region(region, 0, pixels[start..].as_ptr().cast(), u64::from(w));
    text_engine.atlas_mut().clear_dirty();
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
    let buffer =
        device.new_buffer_with_data(ptr, byte_len, MTLResourceOptions::StorageModeShared);
    encoder.set_render_pipeline_state(&pipeline.state);
    encoder.set_vertex_buffer(0, Some(&buffer), 0);
    encoder.set_fragment_texture(0, Some(atlas_tex));
    encoder.set_fragment_sampler_state(0, Some(&pipeline.sampler));
    encoder.draw_primitives_instanced(
        MTLPrimitiveType::TriangleStrip,
        0,
        4,
        vertices.len() as u64,
    );
}

/// Per-frame parameters for [`encode_display_list_text`].
pub struct TextFrameParams<'a> {
    pub list: &'a DisplayList,
    pub text_engine: &'a mut TextEngine,
    pub default_style: FontStyle,
    pub viewport: (f32, f32),
    pub scale_factor: f32,
    pub drawable_size: (u64, u64),
}

/// Uploads `vertices` into `ring` and encodes a textured glyph draw call with zero buffer allocation.
pub fn encode_text_draw_ring(
    device: &Device,
    encoder: &RenderCommandEncoderRef,
    pipeline: &TextPipeline,
    atlas_tex: &Texture,
    ring: &mut crate::encoders::draw::native::MetalBufferRing,
    vertices: &[MetalTextVertex],
) {
    if vertices.is_empty() {
        return;
    }
    let (buffer, offset) = ring.upload(device, vertices);
    encoder.set_render_pipeline_state(&pipeline.state);
    encoder.set_vertex_buffer(0, Some(buffer), offset);
    encoder.set_fragment_texture(0, Some(atlas_tex));
    encoder.set_fragment_sampler_state(0, Some(&pipeline.sampler));
    encoder.draw_primitives_instanced(
        MTLPrimitiveType::TriangleStrip,
        0,
        4,
        vertices.len() as u64,
    );
}

/// Shapes all text/icon commands in `frame.list`, syncs the `R8Unorm` atlas if dirty, and encodes via `ring`.
pub fn encode_display_list_text_ring(
    device: &Device,
    encoder: &RenderCommandEncoderRef,
    pipeline: &TextPipeline,
    atlas_tex: &Texture,
    ring: &mut crate::encoders::draw::native::MetalBufferRing,
    frame: TextFrameParams<'_>,
) -> usize {
    let batches = build_scissored_text_batches(
        frame.list,
        frame.text_engine,
        frame.default_style,
        frame.viewport,
        frame.scale_factor,
        frame.drawable_size,
    );
    if frame.text_engine.atlas().is_dirty() {
        let atlas = frame.text_engine.atlas();
        upload_atlas_r8(
            atlas_tex,
            u64::from(atlas.width()),
            u64::from(atlas.height()),
            atlas.pixels(),
        );
        frame.text_engine.atlas_mut().clear_dirty();
    }
    let count = batches.len();
    for batch in batches {
        apply_scissor(encoder, batch.scissor);
        encode_text_draw_ring(device, encoder, pipeline, atlas_tex, ring, &batch.vertices);
    }
    count
}

/// Shapes all text/icon commands in `frame.list`, syncs the `R8Unorm` atlas if dirty, and encodes Metal draws.
pub fn encode_display_list_text(
    device: &Device,
    encoder: &RenderCommandEncoderRef,
    pipeline: &TextPipeline,
    atlas_tex: &Texture,
    frame: TextFrameParams<'_>,
) -> usize {
    let batches = build_scissored_text_batches(
        frame.list,
        frame.text_engine,
        frame.default_style,
        frame.viewport,
        frame.scale_factor,
        frame.drawable_size,
    );
    if frame.text_engine.atlas().is_dirty() {
        let atlas = frame.text_engine.atlas();
        upload_atlas_r8(
            atlas_tex,
            u64::from(atlas.width()),
            u64::from(atlas.height()),
            atlas.pixels(),
        );
        frame.text_engine.atlas_mut().clear_dirty();
    }
    let count = batches.len();
    for batch in batches {
        apply_scissor(encoder, batch.scissor);
        encode_text_draw(device, encoder, pipeline, atlas_tex, &batch.vertices);
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipelines::text::native::TextPipeline;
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
