use super::*;
use astra_render::{
    BackdropMaterial, ColorRgba, DisplayList, DrawCommand, EffectPolicy, EffectQuality, Rect,
    RichSpan, SharedText, TextDecoration, TextWeightStyle,
};
use astra_text::{FontStyle, TextEngine};

fn cfg(vp: (f32, f32), scale: f32) -> UnifiedFrameConfig {
    UnifiedFrameConfig {
        viewport: vp,
        scale_factor: scale,
        drawable_size: ((vp.0 * scale) as u64, (vp.1 * scale) as u64),
        default_style: FontStyle::Sans,
        effect_quality: EffectQuality::Ultra,
    }
}

#[test]
fn frame_encoder_splits_batches_on_clips_and_culls_offscreen() {
    let c = ColorRgba { r: 0.2, g: 0.5, b: 0.9, a: 1.0 };
    let mut dl = DisplayList::new();
    dl.push(DrawCommand::FillRect { rect: Rect::new(0.0, 0.0, 100.0, 40.0), color: c });
    dl.push(DrawCommand::PushClip { rect: Rect::new(10.0, 10.0, 50.0, 50.0) });
    dl.push(DrawCommand::RoundedRect { rect: Rect::new(12.0, 12.0, 20.0, 20.0), radius: 4.0, color: c });
    dl.push(DrawCommand::PushClip { rect: Rect::new(900.0, 900.0, 10.0, 10.0) });
    dl.push(DrawCommand::FillRect { rect: Rect::new(900.0, 900.0, 5.0, 5.0), color: c });
    dl.push(DrawCommand::PopClip);
    dl.push(DrawCommand::PopClip);

    let batches = build_scissored_quad_batches(&dl, (400.0, 300.0), 2.0, (800, 600));
    assert_eq!(batches.len(), 2);
    assert_eq!(batches[0].scissor.width, 800);
    assert_eq!(batches[1].scissor.x, 20);
    assert_eq!(batches[1].scissor.width, 100);
}

#[test]
fn unified_plan_preserves_strict_painter_order_for_text_behind_modal() {
    let bg = ColorRgba { r: 0.1, g: 0.1, b: 0.15, a: 1.0 };
    let modal = ColorRgba { r: 0.2, g: 0.2, b: 0.28, a: 0.96 };
    let white = ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    let mut dl = DisplayList::new();
    // 1. Base background quad
    dl.push(DrawCommand::FillRect { rect: Rect::new(0.0, 0.0, 400.0, 300.0), color: bg });
    // 2. Base icon (text pipeline)
    dl.push(DrawCommand::Icon { rect: Rect::new(10.0, 10.0, 16.0, 16.0), name: "search".into(), color: white });
    // 3. Modal overlay quad (must render OVER base icon!)
    dl.push(DrawCommand::RoundedRect { rect: Rect::new(40.0, 40.0, 200.0, 120.0), radius: 8.0, color: modal });
    // 4. Modal icon (must render OVER modal quad!)
    dl.push(DrawCommand::Icon { rect: Rect::new(50.0, 50.0, 16.0, 16.0), name: "close".into(), color: white });

    let mut engine = TextEngine::new();
    let plan = build_unified_frame_plan(&dl, &mut engine, &cfg((400.0, 300.0), 2.0));
    assert_eq!(plan.batches.len(), 4, "must emit 4 strictly ordered batches (Quad -> Text -> Quad -> Text)");
    assert!(matches!(plan.batches[0], OrderedDrawBatch::Quads { .. }));
    assert!(matches!(plan.batches[1], OrderedDrawBatch::Text { .. }));
    assert!(matches!(plan.batches[2], OrderedDrawBatch::Quads { .. }));
    assert!(matches!(plan.batches[3], OrderedDrawBatch::Text { .. }));
}

#[test]
fn unified_plan_handles_physical_hairline_backdrop_ripple_vector_and_rich_text() {
    let accent = ColorRgba { r: 0.3, g: 0.6, b: 1.0, a: 1.0 };
    let mut dl = DisplayList::new();
    dl.push(DrawCommand::Hairline { x0: 0.0, y0: 24.0, x1: 200.0, y1: 24.0, color: accent });
    dl.push(DrawCommand::BackdropSurface {
        rect: Rect::new(10.0, 10.0, 180.0, 80.0),
        radius: 10.0,
        material: BackdropMaterial::Frosted {
            tint: ColorRgba { r: 0.12, g: 0.14, b: 0.18, a: 0.6 },
            blur_radius: 16.0,
            saturation: 1.4,
            rim_light: 0.5,
        },
        policy: EffectPolicy::default(),
    });
    dl.push(DrawCommand::Line { start: (10.0, 100.0), end: (180.0, 120.0), width: 2.0, color: accent });
    dl.push(DrawCommand::CubicBezier {
        p0: (10.0, 130.0),
        p1: (60.0, 110.0),
        p2: (120.0, 160.0),
        p3: (180.0, 130.0),
        width: 2.0,
        color: accent,
    });
    dl.push(DrawCommand::Circle {
        center: (100.0, 150.0),
        radius: 8.0,
        fill: Some(accent),
        stroke: Some((1.5, ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 })),
    });
    dl.push(DrawCommand::Ripple {
        rect: Rect::new(10.0, 160.0, 100.0, 32.0),
        radius: 6.0,
        center: (40.0, 176.0),
        ripple_radius: 28.0,
        color: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 0.2 },
    });
    dl.push(DrawCommand::RichTextRun {
        origin: (12.0, 200.0),
        text: SharedText::from("let x = 1;"),
        font_size: 13.0,
        default_style: TextWeightStyle::Mono,
        default_color: accent,
        spans: vec![RichSpan {
            start: 4,
            end: 5,
            color: Some(ColorRgba { r: 1.0, g: 0.3, b: 0.3, a: 1.0 }),
            background: Some(ColorRgba { r: 0.2, g: 0.2, b: 0.3, a: 0.8 }),
            background_radius: 3.0,
            style: Some(TextWeightStyle::MonoBold),
            decoration: TextDecoration::WavyUnderline,
            decoration_color: Some(ColorRgba { r: 1.0, g: 0.2, b: 0.2, a: 1.0 }),
        }],
    });

    let mut engine = TextEngine::new();
    let plan = build_unified_frame_plan(&dl, &mut engine, &cfg((300.0, 260.0), 2.0));
    let quad_verts: usize = plan.batches.iter().filter_map(|b| match b {
        OrderedDrawBatch::Quads { vertices, .. } => Some(vertices.len()),
        _ => None,
    }).sum();
    let ripple_verts: usize = plan.batches.iter().filter_map(|b| match b {
        OrderedDrawBatch::Ripples { vertices, .. } => Some(vertices.len()),
        _ => None,
    }).sum();
    assert!(quad_verts >= 10, "expected hairline + backdrop + line + bezier + circle + rich-text pill/wavy quad instances, got {quad_verts}");
    assert_eq!(ripple_verts, 1, "expected 1 ripple instance");

    // Verify physical 1px hairline at 2x scale has half_size.y == 0.25 logical px (0.5 logical px height = 1 physical px).
    if let OrderedDrawBatch::Quads { vertices, .. } = &plan.batches[0] {
        assert!((vertices[0].half_size[1] - 0.25).abs() < 1e-4, "expected 0.25 logical half-height at 2x scale, got {}", vertices[0].half_size[1]);
    } else {
        panic!("expected first batch to be quads");
    }
}
