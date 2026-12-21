//! Hardware-accelerated `wgpu` rendering backend for Astra UI.
//!
//! Renders crisp anti-aliased SDF rounded rectangles, borders, soft drop shadows,
//! Swash/Rustybuzz `R8` glyph-atlas text, and hardware scissor-clipped viewports over
//! Metal (macOS), Vulkan (Linux/Android), DX12 (Windows), or WebGPU.

pub mod app_runner;
pub mod backend;
pub mod clipboard;
pub mod dynamic_color;
pub mod glass;
pub mod glyphs;
pub mod gpu_cache;
pub mod haptics;
pub mod image_pipeline;
mod node_cache;
pub mod tessellator;
mod tessellator_geom;
pub mod window_chrome;

pub use app_runner::{run_app, ActionContext, AppConfig};
pub use backend::WgpuBackend;
pub use clipboard::{NativeClipboardPort, NativeSoftKeyboardPort};
pub use dynamic_color::{
    install_system_theme_observer, read_system_seed_color, NativeSystemThemePort,
};
pub use glass::{GlassBatch, GlassPipeline, GlassVertex};
pub use glyphs::{glyph_5x7, measure_text_width};
pub use gpu_cache::{GpuFrameStats, LayerSurfaceCache, ReusableVertexBuffer};
pub use haptics::NativeHapticPort;
pub use image_pipeline::{push_image_quad, ImagePipeline, ImageVertex};
pub use tessellator::{
    srgb_to_linear, tessellate_display_list, tessellate_display_list_with_effects, DrawBatch,
    TessellatedLayer, Vertex,
};
pub use window_chrome::{apply_cursor_style, apply_unified_titlebar, ChromeCursor};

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

    #[test]
    fn srgb_to_linear_matches_exact_curve() {
        assert!((srgb_to_linear(0.0) - 0.0).abs() < 1e-6);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        assert!((srgb_to_linear(-0.5) - 0.0).abs() < 1e-6);
        assert!((srgb_to_linear(1.5) - 1.0).abs() < 1e-6);
        let dark_19 = srgb_to_linear(0x19 as f32 / 255.0);
        assert!((dark_19 - 0.00972).abs() < 1e-4, "got {dark_19}");
        let dark_11 = srgb_to_linear(0x11 as f32 / 255.0);
        assert!((dark_11 - 0.00561).abs() < 1e-4, "got {dark_11}");
        let toe = srgb_to_linear(0.04045);
        assert!((toe - 0.04045 / 12.92).abs() < 1e-6);
    }

    #[test]
    fn push_image_quad_emits_six_vertices_in_ndc() {
        let mut verts = Vec::new();
        push_image_quad(&mut verts, Rect::new(0.0, 0.0, 400.0, 300.0), 800.0, 600.0, 12.0, 0.8);
        assert_eq!(verts.len(), 6);
        assert_eq!(verts[0].pos, [-1.0, 1.0]);
        assert_eq!(verts[5].pos, [0.0, 0.0]);
        assert_eq!(verts[0].rect_half_size, [200.0, 150.0]);
        assert_eq!(verts[0].params[0], 12.0);
        assert!((verts[0].params[1] - 0.8).abs() < 1e-6);
    }

    #[test]
    fn aligned_text_run_shifts_x_for_start_center_end() {
        let mut engine = TextEngine::new();
        if !engine.has_fonts() {
            return;
        }
        let min_x_for = |align: astra_render::TextAlign, engine: &mut TextEngine| -> f32 {
            let mut dl = DisplayList::new();
            dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(0.0, 0.0, 400.0, 40.0),
                text: "OK".into(),
                font_size: 14.0,
                style: astra_render::TextWeightStyle::Sans,
                align,
                color: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            });
            let batches = tessellate_display_list(&dl, 400.0, 100.0, 2.0, engine, FontStyle::Sans);
            batches[0].vertices.iter().map(|v| v.pos[0]).fold(f32::INFINITY, f32::min)
        };
        let x_start = min_x_for(astra_render::TextAlign::Start, &mut engine);
        let x_center = min_x_for(astra_render::TextAlign::Center, &mut engine);
        let x_end = min_x_for(astra_render::TextAlign::End, &mut engine);
        assert!(x_start < x_center && x_center < x_end);
    }
}
