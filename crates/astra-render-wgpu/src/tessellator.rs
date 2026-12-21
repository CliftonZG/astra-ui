//! Converts `astra_render::DisplayList` commands into clip-batched SDF + glyph-atlas vertices.

use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use astra_text::{FontStyle, TextEngine};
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

/// Tessellates a [`DisplayList`] into clip-grouped SDF & Swash glyph-atlas draw batches.
pub fn tessellate_display_list(
    list: &DisplayList,
    surface_w: f32,
    surface_h: f32,
    scale_factor: f32,
    text_engine: &mut TextEngine,
    text_style: FontStyle,
) -> Vec<DrawBatch> {
    let w = surface_w.max(1.0);
    let h = surface_h.max(1.0);
    let dpi = scale_factor.clamp(1.0, 4.0);
    let mut clip_stack: Vec<Rect> = Vec::new();
    let mut opacity_stack: Vec<f32> = vec![1.0];
    let mut batches: Vec<DrawBatch> = vec![DrawBatch {
        clip: None,
        vertices: Vec::with_capacity(list.len() * 6),
    }];

    for cmd in &list.commands {
        let opacity = *opacity_stack.last().unwrap_or(&1.0);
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
                let shaped = text_engine.shape_line(text, text_style, *font_size, dpi);
                let out = &mut batches.last_mut().expect("batch").vertices;
                for g in shaped.glyphs {
                    let gw = g.region.width as f32 / dpi;
                    let gh = g.region.height as f32 / dpi;
                    let r = Rect::new(origin.0 + g.x, origin.1 + g.y, gw, gh);
                    push_glyph_quad(out, r, c, [g.region.u0, g.region.v0, g.region.u1, g.region.v1], w, h);
                }
            }
            DrawCommand::PushClip { rect } => {
                let next_clip = match clip_stack.last() {
                    Some(prev) => intersect_rect(*prev, *rect),
                    None => *rect,
                };
                clip_stack.push(next_clip);
                batches.push(DrawBatch {
                    clip: Some(next_clip),
                    vertices: Vec::new(),
                });
            }
            DrawCommand::PopClip => {
                clip_stack.pop();
                batches.push(DrawBatch {
                    clip: clip_stack.last().copied(),
                    vertices: Vec::new(),
                });
            }
            DrawCommand::PushLayer { opacity: layer_op, .. } => {
                opacity_stack.push(opacity * layer_op.clamp(0.0, 1.0));
            }
            DrawCommand::PopLayer => {
                if opacity_stack.len() > 1 {
                    opacity_stack.pop();
                }
            }
            DrawCommand::ImageBlit { .. } => {}
        }
    }

    batches.retain(|b| !b.vertices.is_empty());
    batches
}

fn intersect_rect(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.width).min(b.x + b.width);
    let y1 = (a.y + a.height).min(b.y + b.height);
    Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

fn scale_alpha(c: ColorRgba, opacity: f32) -> [f32; 4] {
    [c.r, c.g, c.b, c.a * opacity]
}

fn to_ndc(x: f32, y: f32, w: f32, h: f32) -> [f32; 2] {
    [(x / w) * 2.0 - 1.0, 1.0 - (y / h) * 2.0]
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
