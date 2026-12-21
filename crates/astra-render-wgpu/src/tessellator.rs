//! Converts `astra_render::DisplayList` commands into clip-batched SDF + glyph-atlas vertices.

use crate::glass::{push_glass_quad, GlassBatch};
use astra_render::{
    BackdropMaterial, ColorRgba, DisplayList, DrawCommand, EffectQuality, Rect, TextWeightStyle,
};
use astra_text::{FontStyle, TextEngine, VectorIcon};
use bytemuck::{Pod, Zeroable};

/// Interleaved GPU vertex matching `shader.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub color: [f32; 4],
    pub uv: [f32; 2],
    pub rect_half_size: [f32; 2],
    /// `(radius, border_width_or_blur, mode, unused)`
    /// `mode`: `0 = rounded fill`, `1 = rounded border`, `2 = shadow`, `3 = glyph atlas`.
    pub params: [f32; 4],
}

impl Vertex {
    /// Vertex buffer layout matching `shader.wgsl`.
    #[must_use]
    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 8,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 24,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 40,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

/// Contiguous range of vertices sharing the same hardware scissor clip rectangle.
#[derive(Debug, Clone)]
pub struct DrawBatch {
    pub clip: Option<Rect>,
    pub vertices: Vec<Vertex>,
}

/// Painter-ordered output of [`tessellate_display_list_with_effects`].
#[derive(Debug, Clone, Default)]
pub struct TessellatedLayer {
    /// UI commands emitted *before* any glass surface (e.g., drop shadows underneath glass).
    pub pre_glass: Vec<DrawBatch>,
    /// Frosted / Liquid Glass backdrop surfaces.
    pub glass: Vec<GlassBatch>,
    /// UI commands emitted *after* glass surfaces (crisp text, inputs, borders on top of glass).
    pub post_glass: Vec<DrawBatch>,
}

/// Tessellates a [`DisplayList`] into clip-grouped SDF & Swash glyph-atlas draw batches
/// (defaulting to [`EffectQuality::Balanced`]).
pub fn tessellate_display_list(
    list: &DisplayList,
    surface_w: f32,
    surface_h: f32,
    scale_factor: f32,
    text_engine: &mut TextEngine,
    text_style: FontStyle,
) -> Vec<DrawBatch> {
    let mut layer = tessellate_display_list_with_effects(
        list,
        surface_w,
        surface_h,
        scale_factor,
        text_engine,
        text_style,
        EffectQuality::Balanced,
    );
    layer.pre_glass.extend(layer.post_glass);
    layer.pre_glass
}

/// Tessellates a [`DisplayList`] into painter-ordered `pre_glass` / `glass` / `post_glass` batches.
pub fn tessellate_display_list_with_effects(
    list: &DisplayList,
    surface_w: f32,
    surface_h: f32,
    scale_factor: f32,
    text_engine: &mut TextEngine,
    text_style: FontStyle,
    effect_quality: EffectQuality,
) -> TessellatedLayer {
    let w = surface_w.max(1.0);
    let h = surface_h.max(1.0);
    let dpi = scale_factor.clamp(1.0, 4.0);
    let mut clip_stack: Vec<Rect> = Vec::new();
    let mut opacity_stack: Vec<f32> = vec![1.0];
    let mut pre_batches: Vec<DrawBatch> = vec![DrawBatch {
        clip: None,
        vertices: Vec::new(),
    }];
    let mut post_batches: Vec<DrawBatch> = vec![DrawBatch {
        clip: None,
        vertices: Vec::with_capacity(list.len() * 6),
    }];
    let mut seen_glass = false;
    let mut glass_batches: Vec<GlassBatch> = vec![GlassBatch {
        clip: None,
        vertices: Vec::new(),
    }];

    for cmd in &list.commands {
        let opacity = *opacity_stack.last().unwrap_or(&1.0);
        let batches = if seen_glass { &mut post_batches } else { &mut pre_batches };
        match cmd {
            DrawCommand::FillRect { rect, color } => {
                push_sdf_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    *rect,
                    scale_alpha(*color, opacity),
                    0.0,
                    0.0,
                    0.0,
                    w,
                    h,
                );
            }
            DrawCommand::RoundedRect { rect, radius, color } => {
                push_sdf_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    *rect,
                    scale_alpha(*color, opacity),
                    *radius,
                    0.0,
                    0.0,
                    w,
                    h,
                );
            }
            DrawCommand::RoundedBorder {
                rect,
                radius,
                width,
                color,
            } => {
                push_sdf_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    *rect,
                    scale_alpha(*color, opacity),
                    *radius,
                    *width,
                    1.0,
                    w,
                    h,
                );
            }
            DrawCommand::Shadow {
                rect,
                radius,
                blur,
                color,
            } => {
                let expanded = Rect::new(
                    rect.x - blur,
                    rect.y - blur,
                    rect.width + blur * 2.0,
                    rect.height + blur * 2.0,
                );
                push_sdf_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    expanded,
                    scale_alpha(*color, opacity),
                    *radius,
                    *blur,
                    2.0,
                    w,
                    h,
                );
            }
            DrawCommand::StrokeRect { rect, width, color } => {
                push_sdf_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    *rect,
                    scale_alpha(*color, opacity),
                    0.0,
                    *width,
                    1.0,
                    w,
                    h,
                );
            }
            DrawCommand::TextRun {
                origin,
                text,
                font_size,
                color,
            } => {
                let c = scale_alpha(*color, opacity);
                let shaped = text_engine.shape_line_cached(text, text_style, *font_size, dpi);
                let out = &mut batches.last_mut().expect("batch").vertices;
                for g in &shaped.glyphs {
                    let gw = g.region.width as f32 / dpi;
                    let gh = g.region.height as f32 / dpi;
                    let r = Rect::new(origin.0 + g.x, origin.1 + g.y, gw, gh);
                    push_glyph_quad(out, r, c, [g.region.u0, g.region.v0, g.region.u1, g.region.v1], w, h);
                }
            }
            DrawCommand::PushClip { rect } => {
                let next_clip = match clip_stack.last() {
                    Some(prev) => prev.intersect(*rect).unwrap_or_default(),
                    None => *rect,
                };
                clip_stack.push(next_clip);
                pre_batches.push(DrawBatch {
                    clip: Some(next_clip),
                    vertices: Vec::new(),
                });
                post_batches.push(DrawBatch {
                    clip: Some(next_clip),
                    vertices: Vec::new(),
                });
                glass_batches.push(GlassBatch {
                    clip: Some(next_clip),
                    vertices: Vec::new(),
                });
            }
            DrawCommand::PopClip => {
                clip_stack.pop();
                let next = clip_stack.last().copied();
                pre_batches.push(DrawBatch {
                    clip: next,
                    vertices: Vec::new(),
                });
                post_batches.push(DrawBatch {
                    clip: next,
                    vertices: Vec::new(),
                });
                glass_batches.push(GlassBatch {
                    clip: next,
                    vertices: Vec::new(),
                });
            }
            DrawCommand::BackdropSurface {
                rect,
                radius,
                material,
                policy,
            } => {
                match material.resolve_for(effect_quality, *policy) {
                    BackdropMaterial::Solid { color } => {
                        push_sdf_quad(
                            &mut batches.last_mut().expect("batch").vertices,
                            *rect,
                            scale_alpha(color, opacity),
                            *radius,
                            0.0,
                            0.0,
                            w,
                            h,
                        );
                    }
                    BackdropMaterial::Tinted { tint, opacity: t_op } => {
                        let col = ColorRgba {
                            r: tint.r,
                            g: tint.g,
                            b: tint.b,
                            a: t_op.clamp(0.0, 1.0) * opacity,
                        };
                        push_sdf_quad(
                            &mut batches.last_mut().expect("batch").vertices,
                            *rect,
                            scale_alpha(col, 1.0),
                            *radius,
                            0.0,
                            0.0,
                            w,
                            h,
                        );
                        push_sdf_quad(
                            &mut batches.last_mut().expect("batch").vertices,
                            *rect,
                            scale_alpha(ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 0.14 }, opacity),
                            *radius,
                            1.0,
                            1.0,
                            w,
                            h,
                        );
                    }
                    BackdropMaterial::Frosted {
                        tint,
                        saturation,
                        rim_light,
                        ..
                    } => {
                        seen_glass = true;
                        push_glass_quad(
                            &mut glass_batches.last_mut().expect("glass").vertices,
                            *rect,
                            w,
                            h,
                            scale_alpha(tint, opacity),
                            [*radius, 0.0, 0.0, rim_light],
                            [12.0, saturation, 0.0, 0.0],
                        );
                    }
                    BackdropMaterial::LiquidGlass {
                        tint,
                        refraction,
                        dispersion,
                        rim_light,
                        thickness,
                        saturation,
                        ..
                    } => {
                        seen_glass = true;
                        push_glass_quad(
                            &mut glass_batches.last_mut().expect("glass").vertices,
                            *rect,
                            w,
                            h,
                            scale_alpha(tint, opacity),
                            [*radius, refraction, dispersion, rim_light],
                            [thickness, saturation, 1.0, 0.0],
                        );
                    }
                    BackdropMaterial::CustomShader { tint, .. } => {
                        push_sdf_quad(
                            &mut batches.last_mut().expect("batch").vertices,
                            *rect,
                            scale_alpha(tint, opacity),
                            *radius,
                            0.0,
                            0.0,
                            w,
                            h,
                        );
                    }
                }
            }
            DrawCommand::PushLayer { opacity: layer_op, .. } => {
                opacity_stack.push(opacity * layer_op.clamp(0.0, 1.0));
            }
            DrawCommand::PopLayer => {
                if opacity_stack.len() > 1 {
                    opacity_stack.pop();
                }
            }
            DrawCommand::StyledTextRun {
                origin,
                text,
                font_size,
                style,
                color,
            } => {
                let c = scale_alpha(*color, opacity);
                let fs = match style {
                    TextWeightStyle::Sans => FontStyle::Sans,
                    TextWeightStyle::SansMedium => FontStyle::SansMedium,
                    TextWeightStyle::SansBold => FontStyle::SansBold,
                    TextWeightStyle::Mono => FontStyle::Mono,
                    TextWeightStyle::MonoBold => FontStyle::MonoBold,
                    TextWeightStyle::MonoItalic => FontStyle::MonoItalic,
                };
                let shaped = text_engine.shape_line_cached(text, fs, *font_size, dpi);
                let out = &mut batches.last_mut().expect("batch").vertices;
                for g in &shaped.glyphs {
                    let gw = g.region.width as f32 / dpi;
                    let gh = g.region.height as f32 / dpi;
                    let r = Rect::new(origin.0 + g.x, origin.1 + g.y, gw, gh);
                    push_glyph_quad(out, r, c, [g.region.u0, g.region.v0, g.region.u1, g.region.v1], w, h);
                }
            }
            DrawCommand::Icon { rect, name, color } => {
                if let Some(icon) = VectorIcon::from_name(name) {
                    let size_px = rect.width.min(rect.height).max(4.0);
                    let region = text_engine.rasterize_icon(icon, size_px, dpi);
                    if region.width > 0 && region.height > 0 {
                        let c = scale_alpha(*color, opacity);
                        let iw = region.width as f32 / dpi;
                        let ih = region.height as f32 / dpi;
                        let r = Rect::new(
                            rect.x + (rect.width - iw) * 0.5,
                            rect.y + (rect.height - ih) * 0.5,
                            iw,
                            ih,
                        );
                        push_glyph_quad(
                            &mut batches.last_mut().expect("batch").vertices,
                            r,
                            c,
                            [region.u0, region.v0, region.u1, region.v1],
                            w,
                            h,
                        );
                    }
                }
            }
            DrawCommand::Ripple {
                rect,
                radius,
                center,
                ripple_radius,
                color,
            } => {
                push_ripple_quad(
                    &mut batches.last_mut().expect("batch").vertices,
                    *rect,
                    *radius,
                    *center,
                    *ripple_radius,
                    scale_alpha(*color, opacity),
                    w,
                    h,
                );
            }
            DrawCommand::ImageBlit { .. } | DrawCommand::RoundedImage { .. } => {}
        }
    }

    pre_batches.retain(|b| !b.vertices.is_empty());
    post_batches.retain(|b| !b.vertices.is_empty());
    glass_batches.retain(|b| !b.vertices.is_empty());
    if !seen_glass {
        // No glass in this layer: keep everything in post_glass for zero extra passes.
        pre_batches.extend(post_batches);
        return TessellatedLayer {
            pre_glass: Vec::new(),
            glass: Vec::new(),
            post_glass: pre_batches,
        };
    }
    TessellatedLayer {
        pre_glass: pre_batches,
        glass: glass_batches,
        post_glass: post_batches,
    }
}

/// Converts a single sRGB color channel in `[0.0, 1.0]` to linear light space.
///
/// Swapchains using an `*Srgb` format automatically encode linear shader outputs back
/// to sRGB, so converting input sRGB colors to linear prevents double-gamma washout.
#[inline]
#[must_use]
pub fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn scale_alpha(c: ColorRgba, opacity: f32) -> [f32; 4] {
    [
        srgb_to_linear(c.r),
        srgb_to_linear(c.g),
        srgb_to_linear(c.b),
        c.a * opacity,
    ]
}

fn to_ndc(x: f32, y: f32, w: f32, h: f32) -> [f32; 2] {
    [(x / w) * 2.0 - 1.0, 1.0 - (y / h) * 2.0]
}

#[allow(clippy::too_many_arguments)]
fn push_ripple_quad(
    out: &mut Vec<Vertex>,
    rect: Rect,
    radius: f32,
    center: (f32, f32),
    ripple_radius: f32,
    color: [f32; 4],
    w: f32,
    h: f32,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 || ripple_radius <= 0.0 {
        return;
    }
    let u = ((center.0 - rect.x) / rect.width).clamp(0.0, 1.0);
    let v = ((center.1 - rect.y) / rect.height).clamp(0.0, 1.0);
    let packed = (u * 1024.0).round() * 2048.0 + (v * 1024.0).round();
    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = rect.x + rect.width;
    let y1 = rect.y + rect.height;
    let half = [rect.width * 0.5, rect.height * 0.5];
    let params = [radius, ripple_radius, 4.0, packed];
    let v0 = Vertex { pos: to_ndc(x0, y0, w, h), color, uv: [0.0, 0.0], rect_half_size: half, params };
    let v1 = Vertex { pos: to_ndc(x1, y0, w, h), color, uv: [1.0, 0.0], rect_half_size: half, params };
    let v2 = Vertex { pos: to_ndc(x1, y1, w, h), color, uv: [1.0, 1.0], rect_half_size: half, params };
    let v3 = Vertex { pos: to_ndc(x0, y1, w, h), color, uv: [0.0, 1.0], rect_half_size: half, params };
    out.extend_from_slice(&[v0, v1, v2, v0, v2, v3]);
}

#[allow(clippy::too_many_arguments)]
fn push_sdf_quad(
    out: &mut Vec<Vertex>,
    rect: Rect,
    color: [f32; 4],
    radius: f32,
    param1: f32,
    mode: f32,
    w: f32,
    h: f32,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let tl = to_ndc(rect.x, rect.y, w, h);
    let tr = to_ndc(rect.x + rect.width, rect.y, w, h);
    let br = to_ndc(rect.x + rect.width, rect.y + rect.height, w, h);
    let bl = to_ndc(rect.x, rect.y + rect.height, w, h);
    let half = [rect.width * 0.5, rect.height * 0.5];
    let params = [radius, param1, mode, 0.0];
    out.extend_from_slice(&[
        Vertex { pos: tl, color, uv: [0.0, 0.0], rect_half_size: half, params },
        Vertex { pos: bl, color, uv: [0.0, 1.0], rect_half_size: half, params },
        Vertex { pos: tr, color, uv: [1.0, 0.0], rect_half_size: half, params },
        Vertex { pos: tr, color, uv: [1.0, 0.0], rect_half_size: half, params },
        Vertex { pos: bl, color, uv: [0.0, 1.0], rect_half_size: half, params },
        Vertex { pos: br, color, uv: [1.0, 1.0], rect_half_size: half, params },
    ]);
}

fn push_glyph_quad(
    out: &mut Vec<Vertex>,
    rect: Rect,
    color: [f32; 4],
    uvs: [f32; 4],
    w: f32,
    h: f32,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let tl = to_ndc(rect.x, rect.y, w, h);
    let tr = to_ndc(rect.x + rect.width, rect.y, w, h);
    let br = to_ndc(rect.x + rect.width, rect.y + rect.height, w, h);
    let bl = to_ndc(rect.x, rect.y + rect.height, w, h);
    let half = [rect.width * 0.5, rect.height * 0.5];
    let params = [0.0, 0.0, 3.0, 0.0];
    out.extend_from_slice(&[
        Vertex { pos: tl, color, uv: [uvs[0], uvs[1]], rect_half_size: half, params },
        Vertex { pos: bl, color, uv: [uvs[0], uvs[3]], rect_half_size: half, params },
        Vertex { pos: tr, color, uv: [uvs[2], uvs[1]], rect_half_size: half, params },
        Vertex { pos: tr, color, uv: [uvs[2], uvs[1]], rect_half_size: half, params },
        Vertex { pos: bl, color, uv: [uvs[0], uvs[3]], rect_half_size: half, params },
        Vertex { pos: br, color, uv: [uvs[2], uvs[3]], rect_half_size: half, params },
    ]);
}
