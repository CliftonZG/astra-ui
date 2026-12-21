//! Hardware-accelerated `wgpu` rendering backend for Astra UI.
//!
//! Renders crisp anti-aliased SDF rounded rectangles, borders, soft drop shadows,
//! Swash/Rustybuzz `R8` glyph-atlas text, and hardware scissor-clipped viewports over
//! Metal (macOS), Vulkan (Linux/Android), DX12 (Windows), or WebGPU.

pub mod app_runner;
pub mod backend;
pub mod glass;
pub mod glyphs;
pub mod gpu_cache;
pub mod tessellator;

pub use app_runner::{run_app, ActionContext, AppConfig};
pub use backend::WgpuBackend;
pub use glass::{GlassBatch, GlassPipeline, GlassVertex};
pub use glyphs::{glyph_5x7, measure_text_width};
pub use gpu_cache::{GpuFrameStats, LayerSurfaceCache, ReusableVertexBuffer};
pub use tessellator::{tessellate_display_list, tessellate_display_list_with_effects, DrawBatch, TessellatedLayer, Vertex};

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
    use astra_text::{FontStyle, TextEngine};

    #[test]
    fn tessellator_splits_batches_on_clip_rect() {
        let mut engine = TextEngine::new();
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(0.0, 0.0, 100.0, 40.0),
            color: ColorRgba { r: 0.2, g: 0.5, b: 0.9, a: 1.0 },
        });
        dl.push(DrawCommand::PushClip {
            rect: Rect::new(10.0, 10.0, 80.0, 20.0),
        });
        dl.push(DrawCommand::RoundedRect {
            rect: Rect::new(0.0, 0.0, 100.0, 40.0),
            radius: 8.0,
            color: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
        });
        dl.push(DrawCommand::PopClip);
        let batches = tessellate_display_list(&dl, 800.0, 600.0, 2.0, &mut engine, FontStyle::Sans);
        assert_eq!(batches.len(), 2);
        assert!(batches[0].clip.is_none());
        assert_eq!(batches[1].clip, Some(Rect::new(10.0, 10.0, 80.0, 20.0)));
    }

    #[test]
    fn nested_push_clip_intersects_rects() {
        let mut engine = TextEngine::new();
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::PushClip {
            rect: Rect::new(10.0, 10.0, 100.0, 100.0),
        });
        dl.push(DrawCommand::PushClip {
            rect: Rect::new(50.0, 60.0, 100.0, 100.0),
        });
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(0.0, 0.0, 200.0, 200.0),
            color: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
        });
        dl.push(DrawCommand::PopClip);
        dl.push(DrawCommand::PopClip);
        let batches = tessellate_display_list(&dl, 800.0, 600.0, 2.0, &mut engine, FontStyle::Sans);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].clip, Some(Rect::new(50.0, 60.0, 60.0, 50.0)));
    }
}
