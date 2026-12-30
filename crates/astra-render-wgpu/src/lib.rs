//! Hardware-accelerated `wgpu` rendering backend for Astra UI.
//!
//! Renders crisp anti-aliased SDF rounded rectangles, borders, soft drop shadows,
//! Swash/Rustybuzz `R8` glyph-atlas text, and hardware scissor-clipped viewports over
//! Metal (macOS), Vulkan (Linux/Android), DX12 (Windows), or WebGPU.

pub mod app_runner;
pub mod platform;
pub mod readback;
pub mod renderer;
pub mod video;

pub use readback::readback_rgba;

pub use platform::{
    accessibility_bridge, clipboard, dynamic_color, file_dialog, haptics, linux_theme,
    window_chrome,
};
pub use renderer::{
    backend, glass, glyphs, gpu_cache, gpu_context, image_bridge, image_pipeline, tessellator,
};
pub(crate) use renderer::{node_cache, tessellator_effects, tessellator_geom, tessellator_primitives, tessellator_text, tessellator_vector};

pub use accessibility_bridge::NativeAccessibilityBridge;
pub use app_runner::{run_app, ActionContext, AppConfig};
#[cfg(not(target_arch = "wasm32"))]
pub use backend::ThreadedWgpuRenderer;
pub use backend::WgpuBackend;
pub use clipboard::{NativeClipboardPort, NativeSoftKeyboardPort};
pub use dynamic_color::{
    install_system_theme_observer, read_system_seed_color, NativeSystemThemePort,
};
pub use file_dialog::NativeFileDialogPort;
pub use glass::{GlassBatch, GlassPassTargets, GlassPipeline, GlassVertex};
pub use glyphs::{glyph_5x7, measure_text_width};
pub use gpu_cache::{GpuFrameStats, LayerSurfaceCache, ReusableVertexBuffer};
pub use gpu_context::GpuContext;
pub use haptics::NativeHapticPort;
pub use image_bridge::{GpuImageBridge, ImageSyncStats};
pub use image_pipeline::{push_image_quad, ImageDrawBatch, ImagePipeline, ImageVertex};
pub use video::{
    compute_video_uv_fit, push_video_quad, ExternalTextureSource, ExternalVideoTexture,
    VideoBindGroupLayouts, VideoColorRange, VideoColorSpace, VideoDrawBatch, VideoFit,
    VideoPipeline, VideoPlaneFormat, VideoPoolConfig, VideoPoolStats, VideoPoolTracker,
    VideoQuadParams, VideoTexturePool, VideoUvRect, VideoVertex,
};
pub use tessellator::{
    srgb_to_linear, tessellate_display_list, tessellate_display_list_with_effects, BatchOp,
    DrawBatch, TessellatedLayer, Vertex,
};
pub use window_chrome::{
    apply_cursor_style, apply_unified_titlebar, install_fullscreen_transition_observer,
    install_macos_vibrancy, is_in_fullscreen_transition, ChromeCursor,
};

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
            color: ColorRgba {
                r: 0.2,
                g: 0.5,
                b: 0.9,
                a: 1.0,
            },
        });
        dl.push(DrawCommand::PushClip {
            rect: Rect::new(10.0, 10.0, 80.0, 20.0),
        });
        dl.push(DrawCommand::RoundedRect {
            rect: Rect::new(0.0, 0.0, 100.0, 40.0),
            radius: 8.0,
            color: ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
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
            color: ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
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
        push_image_quad(
            &mut verts,
            Rect::new(0.0, 0.0, 400.0, 300.0),
            800.0,
            600.0,
            12.0,
            0.8,
        );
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
                color: ColorRgba {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                },
            });
            let batches = tessellate_display_list(&dl, 400.0, 100.0, 2.0, engine, FontStyle::Sans);
            batches[0]
                .vertices
                .iter()
                .map(|v| v.pos[0])
                .fold(f32::INFINITY, f32::min)
        };
        let x_start = min_x_for(astra_render::TextAlign::Start, &mut engine);
        let x_center = min_x_for(astra_render::TextAlign::Center, &mut engine);
        let x_end = min_x_for(astra_render::TextAlign::End, &mut engine);
        assert!(x_start < x_center && x_center < x_end);
    }

    #[test]
    fn hairline_tessellates_to_one_physical_pixel_at_2x_dpi() {
        let mut engine = TextEngine::new();
        let color = ColorRgba {
            r: 0.5,
            g: 0.5,
            b: 0.5,
            a: 1.0,
        };
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::Hairline {
            x0: 10.2,
            y0: 48.3,
            x1: 110.4,
            y1: 48.3,
            color,
        });
        dl.push(DrawCommand::Hairline {
            x0: 20.4,
            y0: 10.0,
            x1: 20.4,
            y1: 90.0,
            color,
        });
        let batches = tessellate_display_list(&dl, 400.0, 200.0, 2.0, &mut engine, FontStyle::Sans);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].vertices.len(), 12);
        // Horizontal hairline: half-height = 0.25 logical px => 0.5 logical px = 1 physical px at 2x DPI.
        let h_half = batches[0].vertices[0].rect_half_size;
        assert!((h_half[1] - 0.25).abs() < 1e-6, "got {h_half:?}");
        assert!((h_half[0] - 50.25).abs() < 1e-6, "got {h_half:?}");
        // Vertical hairline: half-width = 0.25 logical px => 0.5 logical px = 1 physical px at 2x DPI.
        let v_half = batches[0].vertices[6].rect_half_size;
        assert!((v_half[0] - 0.25).abs() < 1e-6, "got {v_half:?}");
        assert!((v_half[1] - 40.0).abs() < 1e-6, "got {v_half:?}");
    }

    #[test]
    fn native_accessibility_bridge_tracks_diffs_focus_and_bounded_announcements() {
        use astra_platform::{
            AccessibilityAnnouncement, AccessibilityBridgePort, SemanticsNode, SemanticsRole,
            SemanticsState, SemanticsTree,
        };

        let node = |id: u64, label: &str| SemanticsNode {
            id,
            role: SemanticsRole::Button,
            label: label.to_owned(),
            state: SemanticsState::default(),
            children: vec![],
            bounds: None,
        };

        let mut bridge = NativeAccessibilityBridge::with_capacity(2);
        let mut t1 = SemanticsTree::new();
        t1.upsert(node(1, "Save"));
        t1.upsert(node(2, "Cancel"));
        bridge.sync_tree(&t1);
        assert_eq!(bridge.last_changed_ids(), &[1, 2]);
        assert_eq!(bridge.snapshot().len(), 2);

        let mut t2 = t1.clone();
        t2.upsert(node(2, "Close"));
        t2.upsert(node(3, "Help"));
        bridge.sync_tree(&t2);
        assert_eq!(bridge.last_changed_ids(), &[2, 3]);
        assert_eq!(bridge.snapshot().get(2).unwrap().label, "Close");

        bridge.set_focus(Some(3));
        assert_eq!(bridge.last_focus(), Some(3));
        bridge.set_focus(None);
        assert_eq!(bridge.last_focus(), None);

        for msg in ["first", "second", "third"] {
            bridge.announce(&AccessibilityAnnouncement {
                message: msg.to_owned(),
                polite: true,
            });
        }
        let drained = bridge.drain_announcements();
        assert_eq!(drained.len(), 2);
        assert_eq!(drained[0].message, "second");
        assert_eq!(drained[1].message, "third");
        assert!(bridge.drain_announcements().is_empty());
    }

    #[test]
    fn linear_gradient_interpolates_corner_colors() {
        let mut engine = TextEngine::new();
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::LinearGradient {
            rect: Rect::new(0.0, 0.0, 200.0, 80.0),
            radius: 8.0,
            angle_deg: 0.0,
            start_color: ColorRgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            end_color: ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        });
        let batches = tessellate_display_list(&dl, 400.0, 200.0, 2.0, &mut engine, FontStyle::Sans);
        assert_eq!(batches.len(), 1);
        let verts = &batches[0].vertices;
        assert_eq!(verts.len(), 6);
        let min_r = verts
            .iter()
            .map(|v| v.color[0])
            .fold(f32::INFINITY, f32::min);
        let max_r = verts
            .iter()
            .map(|v| v.color[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(min_r < 0.01 && max_r > 0.99);
    }

    #[test]
    fn rounded_image_populates_layer_image_batches() {
        let mut engine = TextEngine::new();
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::RoundedImage {
            rect: Rect::new(10.0, 10.0, 120.0, 90.0),
            radius: 12.0,
            texture_id: 77,
            tint: ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.9,
            },
        });
        let layer = tessellate_display_list_with_effects(
            &dl,
            400.0,
            200.0,
            2.0,
            &mut engine,
            FontStyle::Sans,
            astra_render::EffectQuality::Balanced,
        );
        assert_eq!(layer.images.len(), 1);
        assert_eq!(layer.images[0].texture_id, 77);
        assert_eq!(layer.images[0].vertices.len(), 6);
    }

    #[test]
    fn rich_text_run_tessellates_code_pill_glyphs_and_wavy_squiggle() {
        use astra_render::{RichSpan, TextWeightStyle};
        let mut engine = TextEngine::new();
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::RichTextRun {
            origin: (8.0, 8.0),
            text: "fn err()".into(),
            font_size: 13.0,
            default_style: TextWeightStyle::Mono,
            default_color: ColorRgba { r: 0.9, g: 0.9, b: 0.9, a: 1.0 },
            spans: vec![
                RichSpan::new(0, 2).code_pill(ColorRgba { r: 0.2, g: 0.3, b: 0.5, a: 0.6 }, 4.0),
                RichSpan::new(3, 6).wavy_underline(ColorRgba { r: 1.0, g: 0.2, b: 0.2, a: 1.0 }),
            ],
        });
        let batches = tessellate_display_list(&dl, 300.0, 60.0, 2.0, &mut engine, FontStyle::Mono);
        assert_eq!(batches.len(), 1);
        // At least 1 code-pill quad (6 verts) + wavy squiggle dots (>= 6 verts).
        assert!(batches[0].vertices.len() >= 18);
    }

    #[test]
    fn vector_graph_commands_tessellate_line_bezier_and_circle() {
        let mut engine = TextEngine::new();
        let mut dl = DisplayList::new();
        let cyan = ColorRgba { r: 0.2, g: 0.8, b: 0.95, a: 1.0 };
        let white = ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        dl.push(DrawCommand::Line { start: (10.0, 10.0), end: (90.0, 40.0), width: 2.0, color: cyan });
        dl.push(DrawCommand::CubicBezier {
            p0: (10.0, 10.0),
            p1: (10.0, 40.0),
            p2: (60.0, 40.0),
            p3: (60.0, 80.0),
            width: 2.0,
            color: cyan,
        });
        dl.push(DrawCommand::Circle {
            center: (60.0, 80.0),
            radius: 5.0,
            fill: Some(cyan),
            stroke: Some((1.5, white)),
        });
        let batches = tessellate_display_list(&dl, 200.0, 120.0, 2.0, &mut engine, FontStyle::Sans);
        assert_eq!(batches.len(), 1);
        // Line (6) + CubicBezier (>= 8*6) + Circle fill+stroke (12) >= 66 verts.
        assert!(batches[0].vertices.len() >= 66);
    }

    #[test]
    fn rich_surface_commands_emit_expected_modes_and_geometry() {
        let mut engine = TextEngine::new();
        let rect = Rect::new(10.0, 10.0, 120.0, 80.0);
        let cyan = ColorRgba { r: 0.2, g: 0.85, b: 0.95, a: 1.0 };
        let white = ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 0.25 };
        let dark = ColorRgba { r: 0.08, g: 0.09, b: 0.12, a: 1.0 };
        let stops = vec![
            astra_render::GradientStop::new(0.0, cyan),
            astra_render::GradientStop::new(1.0, dark),
        ];

        let mut dl_modes = DisplayList::new();
        dl_modes.push(DrawCommand::SquircleRect { rect, radius: 16.0, smoothing: 0.6, color: dark });
        dl_modes.push(DrawCommand::InnerShadow { rect, radius: 16.0, blur: 6.0, spread: 0.0, offset: (0.0, 1.0), color: white });
        dl_modes.push(DrawCommand::GrainOverlay { rect, radius: 16.0, intensity: 0.04, seed: 7 });
        let batches = tessellate_display_list(&dl_modes, 200.0, 120.0, 2.0, &mut engine, FontStyle::Sans);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].vertices.len(), 18);
        assert_eq!(batches[0].vertices[0].params[2], 6.0);
        assert_eq!(batches[0].vertices[6].params[2], 7.0);
        assert_eq!(batches[0].vertices[12].params[2], 8.0);

        let mut dl_geom = DisplayList::new();
        dl_geom.push(DrawCommand::BorderSides {
            rect,
            radius: 0.0,
            edges: astra_render::BorderEdges::specular(1.0, white, dark),
        });
        dl_geom.push(DrawCommand::MultiLinearGradient {
            rect,
            radius: 12.0,
            angle_deg: 90.0,
            stops: stops.clone(),
        });
        dl_geom.push(DrawCommand::ConicGradient {
            rect,
            radius: 40.0,
            center: (70.0, 50.0),
            start_angle_deg: -90.0,
            stops,
        });
        let mut p = astra_render::VectorPath::new();
        p.move_to(12.0, 12.0).line_to(40.0, 24.0).quad_to(50.0, 10.0, 64.0, 28.0);
        dl_geom.push(DrawCommand::PathStroke {
            path: p,
            width: 2.0,
            cap: astra_render::StrokeCap::Round,
            join: astra_render::StrokeJoin::Round,
            color: cyan,
        });
        let g_batches = tessellate_display_list(&dl_geom, 200.0, 120.0, 2.0, &mut engine, FontStyle::Sans);
        assert_eq!(g_batches.len(), 1);
        // 4 border sides (24) + 16 gradient strips (96) + 36 conic segments (216) + 13 path segments (78) = 414 verts.
        assert_eq!(g_batches[0].vertices.len(), 414);

        let wgsl = include_str!("shaders/shader.wgsl");
        assert!(wgsl.contains("fn sd_squircle"));
        assert!(wgsl.contains("if mode == 6"));
        assert!(wgsl.contains("if mode == 7"));
        assert!(wgsl.contains("if mode == 8"));
    }
}
