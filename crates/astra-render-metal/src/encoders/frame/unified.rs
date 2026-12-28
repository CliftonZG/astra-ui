//! Single-pass painter-order Metal frame planner eliminating Z-order leaks across pipelines.

use super::color_to_linear;
use super::primitives::{
    encode_backdrop, encode_gradient, encode_image, encode_ripple, try_encode_glass_backdrop,
};
use super::vector::{
    push_metal_circle, push_metal_cubic_bezier, push_metal_hairline, push_metal_line_segment,
    push_metal_wavy_underline,
};
use crate::encoders::draw::{push_metal_quad, push_metal_quad_styled};
use crate::encoders::text::{map_text_style, push_metal_glyph_quad, push_metal_glyph_quad_rotated};
use crate::pipelines::glass::MetalGlassVertex;
use crate::pipelines::gradient::MetalGradientVertex;
use crate::pipelines::image::MetalImageVertex;
use crate::pipelines::quad::MetalQuadInstance;
use crate::pipelines::ripple::MetalRippleVertex;
use crate::pipelines::text::MetalTextVertex;
use crate::scissor::{ClipStack, ScissorBounds};
use astra_render::{
    resolve_rich_segments, BackdropMaterial, ColorRgba, DisplayList, DrawCommand, EffectQuality,
    Rect, RichSpan, TextAlign, TextDecoration, TextWeightStyle, VideoFit,
};
use astra_text::{FontStyle, TextEngine, VectorIcon};

/// One contiguous pipeline draw slice in exact [`DisplayList`] painter order.
#[derive(Debug, Clone)]
pub enum OrderedDrawBatch {
    Quads {
        scissor: ScissorBounds,
        vertices: Vec<MetalQuadInstance>,
    },
    Gradients {
        scissor: ScissorBounds,
        vertices: Vec<MetalGradientVertex>,
    },
    Image {
        scissor: ScissorBounds,
        texture_id: u64,
        vertices: Vec<MetalImageVertex>,
    },
    Text {
        scissor: ScissorBounds,
        vertices: Vec<MetalTextVertex>,
    },
    Ripples {
        scissor: ScissorBounds,
        vertices: Vec<MetalRippleVertex>,
    },
    Glass {
        scissor: ScissorBounds,
        vertices: Vec<MetalGlassVertex>,
    },
    Video {
        scissor: ScissorBounds,
        surface_id: u64,
        rect: Rect,
        radius: f32,
        fit: VideoFit,
        opacity: f32,
        viewport: (f32, f32),
    },
}

/// Complete painter-order draw plan produced for a single Metal frame.
#[derive(Debug, Clone, Default)]
pub struct UnifiedFramePlan {
    pub batches: Vec<OrderedDrawBatch>,
    /// Number of times the planner retried due to a mid-frame glyph-atlas epoch recycle.
    pub atlas_retries: u32,
}

impl UnifiedFramePlan {
    /// Returns `true` if any batch in this plan requires the Dual Kawase Liquid Glass pass.
    #[must_use]
    pub fn has_glass(&self) -> bool {
        self.batches
            .iter()
            .any(|b| matches!(b, OrderedDrawBatch::Glass { vertices, .. } if !vertices.is_empty()))
    }
}

/// Configuration for [`build_unified_frame_plan`].
pub struct UnifiedFrameConfig {
    pub viewport: (f32, f32),
    pub scale_factor: f32,
    pub drawable_size: (u64, u64),
    pub default_style: FontStyle,
    pub effect_quality: EffectQuality,
}

/// Walks `list` **once** in exact painter order, emitting contiguous pipeline batches so modals,
/// popovers, text, icons, images, gradients, ripples, backdrops, and vector graphs composite in
/// strict Z-order. Automatically retries once if `text_engine.atlas_epoch()` advances mid-frame.
#[must_use]
pub fn build_unified_frame_plan(
    list: &DisplayList,
    text_engine: &mut TextEngine,
    cfg: &UnifiedFrameConfig,
) -> UnifiedFramePlan {
    let epoch = text_engine.atlas_epoch();
    let batches = build_once(list, text_engine, cfg);
    if text_engine.atlas_epoch() != epoch {
        let retried = build_once(list, text_engine, cfg);
        return UnifiedFramePlan {
            batches: retried,
            atlas_retries: 1,
        };
    }
    UnifiedFramePlan {
        batches,
        atlas_retries: 0,
    }
}

struct PlanBuilder {
    batches: Vec<OrderedDrawBatch>,
}

impl PlanBuilder {
    fn new() -> Self {
        Self {
            batches: Vec::new(),
        }
    }

    fn quads(&mut self, scissor: ScissorBounds) -> &mut Vec<MetalQuadInstance> {
        if !matches!(
            self.batches.last(),
            Some(OrderedDrawBatch::Quads { scissor: s, .. }) if *s == scissor
        ) {
            self.batches.push(OrderedDrawBatch::Quads {
                scissor,
                vertices: Vec::new(),
            });
        }
        match self.batches.last_mut().expect("quad batch") {
            OrderedDrawBatch::Quads { vertices, .. } => vertices,
            _ => unreachable!(),
        }
    }

    fn gradients(&mut self, scissor: ScissorBounds) -> &mut Vec<MetalGradientVertex> {
        if !matches!(
            self.batches.last(),
            Some(OrderedDrawBatch::Gradients { scissor: s, .. }) if *s == scissor
        ) {
            self.batches.push(OrderedDrawBatch::Gradients {
                scissor,
                vertices: Vec::new(),
            });
        }
        match self.batches.last_mut().expect("gradient batch") {
            OrderedDrawBatch::Gradients { vertices, .. } => vertices,
            _ => unreachable!(),
        }
    }

    fn image(&mut self, scissor: ScissorBounds, texture_id: u64) -> &mut Vec<MetalImageVertex> {
        if !matches!(
            self.batches.last(),
            Some(OrderedDrawBatch::Image { scissor: s, texture_id: tid, .. })
                if *s == scissor && *tid == texture_id
        ) {
            self.batches.push(OrderedDrawBatch::Image {
                scissor,
                texture_id,
                vertices: Vec::new(),
            });
        }
        match self.batches.last_mut().expect("image batch") {
            OrderedDrawBatch::Image { vertices, .. } => vertices,
            _ => unreachable!(),
        }
    }

    fn text(&mut self, scissor: ScissorBounds) -> &mut Vec<MetalTextVertex> {
        if !matches!(
            self.batches.last(),
            Some(OrderedDrawBatch::Text { scissor: s, .. }) if *s == scissor
        ) {
            self.batches.push(OrderedDrawBatch::Text {
                scissor,
                vertices: Vec::new(),
            });
        }
        match self.batches.last_mut().expect("text batch") {
            OrderedDrawBatch::Text { vertices, .. } => vertices,
            _ => unreachable!(),
        }
    }

    fn ripples(&mut self, scissor: ScissorBounds) -> &mut Vec<MetalRippleVertex> {
        if !matches!(
            self.batches.last(),
            Some(OrderedDrawBatch::Ripples { scissor: s, .. }) if *s == scissor
        ) {
            self.batches.push(OrderedDrawBatch::Ripples {
                scissor,
                vertices: Vec::new(),
            });
        }
        match self.batches.last_mut().expect("ripple batch") {
            OrderedDrawBatch::Ripples { vertices, .. } => vertices,
            _ => unreachable!(),
        }
    }

    fn glass(&mut self, scissor: ScissorBounds) -> &mut Vec<MetalGlassVertex> {
        if !matches!(
            self.batches.last(),
            Some(OrderedDrawBatch::Glass { scissor: s, .. }) if *s == scissor
        ) {
            self.batches.push(OrderedDrawBatch::Glass {
                scissor,
                vertices: Vec::new(),
            });
        }
        match self.batches.last_mut().expect("glass batch") {
            OrderedDrawBatch::Glass { vertices, .. } => vertices,
            _ => unreachable!(),
        }
    }
}

fn build_once(
    list: &DisplayList,
    text_engine: &mut TextEngine,
    cfg: &UnifiedFrameConfig,
) -> Vec<OrderedDrawBatch> {
    let dpi = if cfg.scale_factor.is_finite() && cfg.scale_factor > 0.0 {
        cfg.scale_factor
    } else {
        1.0
    };
    let mut clips = ClipStack::new();
    let mut opacity_stack = vec![1.0_f32];
    let mut plan = PlanBuilder::new();

    for cmd in &list.commands {
        let opacity = *opacity_stack.last().unwrap_or(&1.0);
        match cmd {
            DrawCommand::PushLayer { opacity: op, .. } => {
                opacity_stack.push((opacity * *op).clamp(0.0, 1.0));
                continue;
            }
            DrawCommand::PopLayer => {
                if opacity_stack.len() > 1 {
                    opacity_stack.pop();
                }
                continue;
            }
            DrawCommand::PushClip { rect } => {
                clips.push(*rect);
                continue;
            }
            DrawCommand::PopClip => {
                clips.pop();
                continue;
            }
            _ => {}
        }
        let Some(scissor) = clips.active_scissor(dpi, cfg.drawable_size.0, cfg.drawable_size.1)
        else {
            continue;
        };
        encode_command(cmd, scissor, opacity, dpi, text_engine, cfg, &mut plan);
    }
    plan.batches
}

fn encode_command(
    cmd: &DrawCommand,
    scissor: ScissorBounds,
    opacity: f32,
    dpi: f32,
    text_engine: &mut TextEngine,
    cfg: &UnifiedFrameConfig,
    plan: &mut PlanBuilder,
) {
    let vp = cfg.viewport;
    match cmd {
        DrawCommand::FillRect { rect, color } => {
            push_metal_quad(plan.quads(scissor), *rect, vp, color_to_linear(*color, opacity), 0.0);
        }
        DrawCommand::RoundedRect { rect, radius, color } => {
            push_metal_quad(plan.quads(scissor), *rect, vp, color_to_linear(*color, opacity), *radius);
        }
        DrawCommand::RoundedBorder { rect, radius, width, color } => {
            push_metal_quad_styled(
                plan.quads(scissor),
                *rect,
                vp,
                color_to_linear(*color, opacity),
                *radius,
                width.max(0.5),
            );
        }
        DrawCommand::StrokeRect { rect, width, color } => {
            let w = width.max(0.5);
            let c = color_to_linear(*color, opacity);
            let out = plan.quads(scissor);
            push_metal_quad(out, Rect::new(rect.x, rect.y, rect.width, w), vp, c, 0.0);
            push_metal_quad(out, Rect::new(rect.x, rect.y + rect.height - w, rect.width, w), vp, c, 0.0);
            push_metal_quad(out, Rect::new(rect.x, rect.y, w, rect.height), vp, c, 0.0);
            push_metal_quad(out, Rect::new(rect.x + rect.width - w, rect.y, w, rect.height), vp, c, 0.0);
        }
        DrawCommand::Shadow { rect, radius, blur, color } => {
            crate::encoders::draw::push_metal_quad_shadow(
                plan.quads(scissor),
                *rect,
                vp,
                color_to_linear(*color, opacity),
                *radius,
                *blur,
            );
        }
        DrawCommand::SquircleRect { rect, radius, smoothing, color } => {
            let eff_r = (*radius * (1.0 + 0.14 * smoothing.clamp(0.0, 1.0)))
                .min(rect.width.min(rect.height) * 0.5);
            push_metal_quad(plan.quads(scissor), *rect, vp, color_to_linear(*color, opacity), eff_r);
        }
        DrawCommand::BorderSides { rect, radius: _, edges } => {
            let out = plan.quads(scissor);
            let (tw, tc) = edges.top;
            let (rw, rc) = edges.right;
            let (bw, bc) = edges.bottom;
            let (lw, lc) = edges.left;
            if tw > 0.0 {
                push_metal_quad(out, Rect::new(rect.x, rect.y, rect.width, tw), vp, color_to_linear(tc, opacity), 0.0);
            }
            if bw > 0.0 {
                push_metal_quad(out, Rect::new(rect.x, rect.y + rect.height - bw, rect.width, bw), vp, color_to_linear(bc, opacity), 0.0);
            }
            if lw > 0.0 {
                push_metal_quad(out, Rect::new(rect.x, rect.y + tw, lw, (rect.height - tw - bw).max(0.0)), vp, color_to_linear(lc, opacity), 0.0);
            }
            if rw > 0.0 {
                push_metal_quad(out, Rect::new(rect.x + rect.width - rw, rect.y + tw, rw, (rect.height - tw - bw).max(0.0)), vp, color_to_linear(rc, opacity), 0.0);
            }
        }
        DrawCommand::InnerShadow { rect, radius, blur: _, spread: _, offset: _, color } => {
            push_metal_quad(plan.quads(scissor), *rect, vp, color_to_linear(*color, opacity * 0.25), *radius);
        }
        DrawCommand::MultiLinearGradient { rect, radius, angle_deg, stops } => {
            let out = plan.quads(scissor);
            let steps = 16usize;
            let vertical = (angle_deg.rem_euclid(180.0) - 90.0).abs() < 45.0;
            for i in 0..steps {
                let t0 = i as f32 / steps as f32;
                let t1 = (i + 1) as f32 / steps as f32;
                let c = color_to_linear(astra_render::sample_gradient_stops(stops, (t0 + t1) * 0.5), opacity);
                let slice = if vertical {
                    Rect::new(rect.x, rect.y + rect.height * t0, rect.width, rect.height * (t1 - t0) + 0.5)
                } else {
                    Rect::new(rect.x + rect.width * t0, rect.y, rect.width * (t1 - t0) + 0.5, rect.height)
                };
                let r = if i == 0 || i + 1 == steps { *radius * 0.5 } else { 0.0 };
                push_metal_quad(out, slice, vp, c, r);
            }
        }
        DrawCommand::ConicGradient { rect, radius, center: _, start_angle_deg: _, stops } => {
            let mid = astra_render::sample_gradient_stops(stops, 0.5);
            push_metal_quad(plan.quads(scissor), *rect, vp, color_to_linear(mid, opacity), *radius);
        }
        DrawCommand::GrainOverlay { rect, radius, intensity, seed } => {
            let alpha = (intensity.clamp(0.0, 0.15) * opacity).max(0.0);
            if alpha > 1e-4 {
                let base = if seed % 2 == 0 {
                    ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: alpha }
                } else {
                    ColorRgba { r: 0.0, g: 0.0, b: 0.0, a: alpha }
                };
                push_metal_quad(plan.quads(scissor), *rect, vp, color_to_linear(base, 1.0), *radius);
            }
        }
        DrawCommand::GradientMask { .. }
        | DrawCommand::PathFill { .. }
        | DrawCommand::PathStroke { .. }
        | DrawCommand::PushLayerBlend { .. } => {}
        DrawCommand::ChamferRect { rect, cut, color } => {
            let c = color_to_linear(*color, opacity);
            let k = cut.max(0.0).min(rect.width.min(rect.height) * 0.5);
            let out = plan.quads(scissor);
            if k <= 0.5 {
                push_metal_quad(out, *rect, vp, c, 0.0);
            } else {
                // Center horizontal body + 1px stepped 45-degree chamfer caps top and bottom.
                push_metal_quad(out, Rect::new(rect.x, rect.y + k, rect.width, (rect.height - 2.0 * k).max(0.0)), vp, c, 0.0);
                let steps = k.ceil() as i32;
                for i in 0..steps {
                    let inset = (k - i as f32).max(0.0);
                    let w = (rect.width - 2.0 * inset).max(0.0);
                    let x = rect.x + inset;
                    push_metal_quad(out, Rect::new(x, rect.y + i as f32, w, 1.0), vp, c, 0.0);
                    push_metal_quad(out, Rect::new(x, rect.y + rect.height - 1.0 - i as f32, w, 1.0), vp, c, 0.0);
                }
            }
        }
        DrawCommand::GradientTextRun {
            rect,
            text,
            font_size,
            start_color,
            end_color,
            ..
        } => {
            let shaped = text_engine.shape_line_cached_polarity(
                text,
                cfg.default_style,
                *font_size,
                dpi,
                is_light_on_dark(*start_color),
            );
            let total_w = shaped.width.max(1.0);
            let c0 = color_to_linear(*start_color, opacity);
            let c1 = color_to_linear(*end_color, opacity);
            let ox = (rect.x * dpi).round() / dpi;
            let oy = ((rect.y + (rect.height - shaped.line_height) * 0.5) * dpi).round() / dpi;
            let out = plan.text(scissor);
            for g in &shaped.glyphs {
                let r = &g.region;
                let t = (g.x / total_w).clamp(0.0, 1.0);
                let col = ColorRgba {
                    r: c0.r + (c1.r - c0.r) * t,
                    g: c0.g + (c1.g - c0.g) * t,
                    b: c0.b + (c1.b - c0.b) * t,
                    a: c0.a + (c1.a - c0.a) * t,
                };
                let gr = Rect::new(
                    ox + g.x,
                    oy + g.y,
                    r.width as f32 * g.scale / dpi,
                    r.height as f32 * g.scale / dpi,
                );
                push_metal_glyph_quad(out, gr, (r.u0, r.v0, r.u1, r.v1), vp, col);
            }
        }
        DrawCommand::RotatedTextRun {
            origin,
            angle_deg,
            text,
            font_size,
            color,
            ..
        } => {
            let shaped = text_engine.shape_line_cached_polarity(
                text,
                cfg.default_style,
                *font_size,
                dpi,
                is_light_on_dark(*color),
            );
            let col = color_to_linear(*color, opacity);
            let vw = vp.0.max(1.0);
            let vh = vp.1.max(1.0);
            let pivot_x = (origin[0] / vw) * 2.0 - 1.0;
            let pivot_y = 1.0 - (origin[1] / vh) * 2.0;
            let rot_xform = [-angle_deg.to_radians(), pivot_x, pivot_y, vw / vh];
            let ox = (origin[0] * dpi).round() / dpi;
            let oy = (origin[1] * dpi).round() / dpi;
            let out = plan.text(scissor);
            for g in &shaped.glyphs {
                let r = &g.region;
                let gr = Rect::new(
                    ox + g.x,
                    oy + g.y,
                    r.width as f32 * g.scale / dpi,
                    r.height as f32 * g.scale / dpi,
                );
                push_metal_glyph_quad_rotated(
                    out,
                    gr,
                    (r.u0, r.v0, r.u1, r.v1),
                    vp,
                    col,
                    rot_xform,
                );
            }
        }
        DrawCommand::Hairline { x0, y0, x1, y1, color } => {
            push_metal_hairline(plan.quads(scissor), (*x0, *y0), (*x1, *y1), vp, dpi, color_to_linear(*color, opacity));
        }
        DrawCommand::Line { start, end, width, color } => {
            push_metal_line_segment(plan.quads(scissor), *start, *end, *width, vp, color_to_linear(*color, opacity));
        }
        DrawCommand::CubicBezier { p0, p1, p2, p3, width, color } => {
            push_metal_cubic_bezier(plan.quads(scissor), *p0, *p1, *p2, *p3, *width, vp, color_to_linear(*color, opacity));
        }
        DrawCommand::Circle { center, radius, fill, stroke } => {
            push_metal_circle(
                plan.quads(scissor),
                *center,
                *radius,
                fill.map(|c| color_to_linear(c, opacity)),
                stroke.map(|(w, c)| (w, color_to_linear(c, opacity))),
                vp,
            );
        }
        DrawCommand::BackdropSurface { rect, radius, material, policy } => {
            let resolved = material.resolve_for(cfg.effect_quality, *policy);
            if matches!(resolved, BackdropMaterial::Frosted { .. } | BackdropMaterial::LiquidGlass { .. }) {
                try_encode_glass_backdrop(plan.glass(scissor), *rect, *radius, resolved, opacity, dpi, vp);
            } else {
                encode_backdrop(plan.quads(scissor), *rect, *radius, resolved, opacity, vp);
            }
        }
        DrawCommand::Ripple { rect, radius, center, ripple_radius, color } => {
            encode_ripple(plan.ripples(scissor), *rect, *radius, *center, *ripple_radius, color_to_linear(*color, opacity), vp);
        }
        DrawCommand::LinearGradient { rect, radius, angle_deg, start_color, end_color } => {
            encode_gradient(plan.gradients(scissor), *rect, *radius, *angle_deg, color_to_linear(*start_color, opacity), color_to_linear(*end_color, opacity), vp);
        }
        DrawCommand::RadialGradient { rect, radius, gradient_radius, inner_color, outer_color, .. } => {
            super::primitives::encode_radial_gradient(plan.gradients(scissor), *rect, *radius, *gradient_radius, color_to_linear(*inner_color, opacity), color_to_linear(*outer_color, opacity), vp);
        }
        DrawCommand::ImageBlit { rect, texture_id } => {
            let white = ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
            encode_image(plan.image(scissor, *texture_id), *rect, 0.0, color_to_linear(white, opacity), vp);
        }
        DrawCommand::RoundedImage { rect, radius, texture_id, tint } => {
            encode_image(plan.image(scissor, *texture_id), *rect, *radius, color_to_linear(*tint, opacity), vp);
        }
        DrawCommand::VideoSurface { rect, radius, surface_id, fit, opacity: vid_opacity } => {
            plan.batches.push(OrderedDrawBatch::Video {
                scissor,
                surface_id: *surface_id,
                rect: *rect,
                radius: *radius,
                fit: *fit,
                opacity: (*vid_opacity * opacity).clamp(0.0, 1.0),
                viewport: vp,
            });
        }
        DrawCommand::TextRun { origin, text, font_size, color } => {
            let shaped = text_engine.shape_line_cached_polarity(text, cfg.default_style, *font_size, dpi, is_light_on_dark(*color));
            push_shaped_glyphs(plan.text(scissor), &shaped, *origin, color_to_linear(*color, opacity), vp, dpi);
        }
        DrawCommand::StyledTextRun { origin, text, font_size, style, color } => {
            let shaped = text_engine.shape_line_cached_polarity(text, map_text_style(*style), *font_size, dpi, is_light_on_dark(*color));
            push_shaped_glyphs(plan.text(scissor), &shaped, *origin, color_to_linear(*color, opacity), vp, dpi);
        }
        DrawCommand::AlignedTextRun { rect, text, font_size, style, align, color } => {
            let shaped = text_engine.shape_line_cached_polarity(text, map_text_style(*style), *font_size, dpi, is_light_on_dark(*color));
            let ox = match align {
                TextAlign::Start => rect.x,
                TextAlign::Center => rect.x + (rect.width - shaped.width) * 0.5,
                TextAlign::End => rect.x + rect.width - shaped.width,
            };
            let oy = rect.y + (rect.height - shaped.line_height) * 0.5;
            push_shaped_glyphs(plan.text(scissor), &shaped, (ox, oy), color_to_linear(*color, opacity), vp, dpi);
        }
        DrawCommand::TrackedTextRun { rect, text, font_size, style, align, letter_spacing, color } => {
            let base = text_engine.shape_line_cached_polarity(text, map_text_style(*style), *font_size, dpi, is_light_on_dark(*color));
            let shaped = base.with_letter_spacing(*letter_spacing);
            let ox = match align {
                TextAlign::Start => rect.x,
                TextAlign::Center => rect.x + (rect.width - shaped.width) * 0.5,
                TextAlign::End => rect.x + rect.width - shaped.width,
            };
            let oy = rect.y + (rect.height - shaped.line_height) * 0.5;
            push_shaped_glyphs(plan.text(scissor), &shaped, (ox, oy), color_to_linear(*color, opacity), vp, dpi);
        }
        DrawCommand::RichTextRun { origin, text, font_size, default_style, default_color, spans } => {
            encode_rich_text(
                plan,
                scissor,
                RichTextArgs {
                    origin: *origin,
                    text: text.as_str(),
                    font_size: *font_size,
                    default_style: *default_style,
                    default_color: *default_color,
                    spans,
                    opacity,
                    dpi,
                    viewport: vp,
                },
                text_engine,
            );
        }
        DrawCommand::Icon { rect, name, color } => {
            if let Some(icon) = VectorIcon::from_name(name) {
                let size_px = rect.width.min(rect.height).max(4.0);
                let r = text_engine.rasterize_icon(icon, size_px, dpi);
                if r.width > 0 && r.height > 0 {
                    let iw = r.width as f32 / dpi;
                    let ih = r.height as f32 / dpi;
                    let ix = ((rect.x + (rect.width - iw) * 0.5) * dpi).round() / dpi;
                    let iy = ((rect.y + (rect.height - ih) * 0.5) * dpi).round() / dpi;
                    let ir = Rect::new(ix, iy, iw, ih);
                    push_metal_glyph_quad(plan.text(scissor), ir, (r.u0, r.v0, r.u1, r.v1), vp, color_to_linear(*color, opacity));
                }
            }
        }
        DrawCommand::PushClip { .. } | DrawCommand::PopClip | DrawCommand::PushLayer { .. } | DrawCommand::PopLayer => {}
    }
}

#[inline]
pub(crate) fn is_light_on_dark(c: ColorRgba) -> bool {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b >= 0.38
}

fn push_shaped_glyphs(
    out: &mut Vec<MetalTextVertex>,
    shaped: &astra_text::ShapedLine,
    origin: (f32, f32),
    color: ColorRgba,
    viewport: (f32, f32),
    dpi: f32,
) {
    let ox = (origin.0 * dpi).round() / dpi;
    let oy = (origin.1 * dpi).round() / dpi;
    for g in &shaped.glyphs {
        let r = &g.region;
        let rect = Rect::new(
            ox + g.x,
            oy + g.y,
            r.width as f32 * g.scale / dpi,
            r.height as f32 * g.scale / dpi,
        );
        push_metal_glyph_quad(out, rect, (r.u0, r.v0, r.u1, r.v1), viewport, color);
    }
}

struct RichTextArgs<'a> {
    origin: (f32, f32),
    text: &'a str,
    font_size: f32,
    default_style: TextWeightStyle,
    default_color: ColorRgba,
    spans: &'a [RichSpan],
    opacity: f32,
    dpi: f32,
    viewport: (f32, f32),
}

fn encode_rich_text(
    plan: &mut PlanBuilder,
    scissor: ScissorBounds,
    args: RichTextArgs<'_>,
    text_engine: &mut TextEngine,
) {
    let segments = resolve_rich_segments(args.text, args.default_style, args.default_color, args.spans);
    let mut cursor_x = args.origin.0;
    let mut positioned = Vec::with_capacity(segments.len());

    // Pass 1: shape segments & paint background pills before glyphs.
    for seg in segments {
        let shaped = text_engine.shape_line_cached_polarity(
            seg.slice,
            map_text_style(seg.style),
            args.font_size,
            args.dpi,
            is_light_on_dark(seg.color),
        );
        let seg_x = cursor_x;
        let seg_w = shaped.width;
        let seg_h = shaped.line_height.max(args.font_size * 1.2);
        cursor_x += seg_w;
        if let Some(bg) = seg.background {
            let pill = Rect::new(seg_x - 2.0, args.origin.1 - 1.0, seg_w + 4.0, seg_h + 2.0);
            push_metal_quad(
                plan.quads(scissor),
                pill,
                args.viewport,
                color_to_linear(bg, args.opacity),
                seg.background_radius.max(0.0),
            );
        }
        positioned.push((seg, seg_x, seg_w, seg_h, shaped));
    }

    // Pass 2: glyphs.
    {
        let out = plan.text(scissor);
        for (seg, seg_x, _, _, shaped) in &positioned {
            push_shaped_glyphs(
                out,
                shaped,
                (*seg_x, args.origin.1),
                color_to_linear(seg.color, args.opacity),
                args.viewport,
                args.dpi,
            );
        }
    }

    // Pass 3: decorations (underline, wavy squiggle, strikethrough).
    for (seg, seg_x, seg_w, seg_h, _) in &positioned {
        let dec_color = color_to_linear(seg.decoration_color, args.opacity);
        match seg.decoration {
            TextDecoration::None => {}
            TextDecoration::Underline => {
                let y = args.origin.1 + seg_h - 1.0;
                push_metal_hairline(plan.quads(scissor), (*seg_x, y), (*seg_x + *seg_w, y), args.viewport, args.dpi, dec_color);
            }
            TextDecoration::Strikethrough => {
                let y = args.origin.1 + seg_h * 0.52;
                push_metal_hairline(plan.quads(scissor), (*seg_x, y), (*seg_x + *seg_w, y), args.viewport, args.dpi, dec_color);
            }
            TextDecoration::WavyUnderline => {
                let y = args.origin.1 + seg_h - 1.0;
                push_metal_wavy_underline(plan.quads(scissor), *seg_x, y, *seg_w, args.viewport, dec_color);
            }
        }
    }
}
