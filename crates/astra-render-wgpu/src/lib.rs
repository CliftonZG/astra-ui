//! Hardware-accelerated `wgpu` rendering backend for Astra UI.
//!
//! Converts `astra_render::DisplayList` commands into batched GPU triangles rendered over
//! Metal (macOS), Vulkan (Linux/Android), DX12 (Windows), or WebGPU.

pub mod backend;
pub mod glyphs;
pub mod tessellator;

pub use backend::WgpuBackend;
pub use glyphs::{glyph_5x7, measure_text_width};
pub use tessellator::{tessellate_display_list, Vertex};

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};

    #[test]
    fn tessellator_emits_six_vertices_per_fill_rect() {
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(10.0, 20.0, 100.0, 50.0),
            color: ColorRgba { r: 0.2, g: 0.5, b: 0.9, a: 1.0 },
        });
        let verts = tessellate_display_list(&dl, 800.0, 600.0);
        assert_eq!(verts.len(), 6);
    }
}
