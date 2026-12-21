//! Converts `astra_render::DisplayList` commands into batched GPU vertices in NDC space.

use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use bytemuck::{Pod, Zeroable};

use crate::glyphs::glyph_5x7;

/// Interleaved GPU vertex for colored 2D UI geometry.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub color: [f32; 4],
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
                    offset: std::mem::size_of::<[f32; 2]>() as wgpu::BufferAddress,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

/// Tessellates a [`DisplayList`] into a triangle list in normalized device coordinates.
#[must_use]
pub fn tessellate_display_list(list: &DisplayList, surface_w: f32, surface_h: f32) -> Vec<Vertex> {
    let w = surface_w.max(1.0);
    let h = surface_h.max(1.0);
    let mut vertices = Vec::with_capacity(list.len() * 6);
    let mut opacity_stack: Vec<f32> = vec![1.0];

    for cmd in &list.commands {
        let opacity = *opacity_stack.last().unwrap_or(&1.0);
        match cmd {
            DrawCommand::FillRect { rect, color } => {
                push_rect(&mut vertices, *rect, scale_alpha(*color, opacity), w, h);
            }
            DrawCommand::RoundedRect { rect, radius, color } => {
                push_rounded_rect(&mut vertices, *rect, *radius, scale_alpha(*color, opacity), w, h);
            }
            DrawCommand::StrokeRect { rect, width, color } => {
                let c = scale_alpha(*color, opacity);
                let bw = width.max(1.0);
                push_rect(&mut vertices, Rect::new(rect.x, rect.y, rect.width, bw), c, w, h);
                push_rect(
                    &mut vertices,
                    Rect::new(rect.x, rect.y + rect.height - bw, rect.width, bw),
                    c,
                    w,
                    h,
                );
                push_rect(&mut vertices, Rect::new(rect.x, rect.y, bw, rect.height), c, w, h);
                push_rect(
                    &mut vertices,
                    Rect::new(rect.x + rect.width - bw, rect.y, bw, rect.height),
                    c,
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
                push_text(&mut vertices, *origin, text, *font_size, scale_alpha(*color, opacity), w, h);
            }
            DrawCommand::PushLayer { opacity: layer_op, .. } => {
                opacity_stack.push(opacity * layer_op.clamp(0.0, 1.0));
            }
            DrawCommand::PopLayer => {
                if opacity_stack.len() > 1 {
                    opacity_stack.pop();
                }
            }
            DrawCommand::ImageBlit { .. } | DrawCommand::PushClip { .. } | DrawCommand::PopClip => {}
        }
    }
    vertices
}

fn scale_alpha(c: ColorRgba, opacity: f32) -> [f32; 4] {
    [c.r, c.g, c.b, c.a * opacity]
}

fn to_ndc(x: f32, y: f32, w: f32, h: f32) -> [f32; 2] {
    [(x / w) * 2.0 - 1.0, 1.0 - (y / h) * 2.0]
}

fn push_rect(out: &mut Vec<Vertex>, rect: Rect, color: [f32; 4], w: f32, h: f32) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let tl = to_ndc(rect.x, rect.y, w, h);
    let tr = to_ndc(rect.x + rect.width, rect.y, w, h);
    let br = to_ndc(rect.x + rect.width, rect.y + rect.height, w, h);
    let bl = to_ndc(rect.x, rect.y + rect.height, w, h);
    out.extend_from_slice(&[
        Vertex { pos: tl, color },
        Vertex { pos: bl, color },
        Vertex { pos: tr, color },
        Vertex { pos: tr, color },
        Vertex { pos: bl, color },
        Vertex { pos: br, color },
    ]);
}

fn push_rounded_rect(out: &mut Vec<Vertex>, rect: Rect, radius: f32, color: [f32; 4], w: f32, h: f32) {
    let r = radius.clamp(0.0, (rect.width.min(rect.height)) * 0.5);
    if r < 1.5 {
        push_rect(out, rect, color, w, h);
        return;
    }
    // Clean chamfered/beveled approximation via 3 overlapping rects (zero curve bloat).
    let step = (r * 0.45).max(1.0);
    push_rect(out, Rect::new(rect.x + r, rect.y, rect.width - r * 2.0, rect.height), color, w, h);
    push_rect(out, Rect::new(rect.x + step, rect.y + step, rect.width - step * 2.0, rect.height - step * 2.0), color, w, h);
    push_rect(out, Rect::new(rect.x, rect.y + r, rect.width, rect.height - r * 2.0), color, w, h);
}

fn push_text(
    out: &mut Vec<Vertex>,
    origin: (f32, f32),
    text: &str,
    font_size: f32,
    color: [f32; 4],
    w: f32,
    h: f32,
) {
    let px = (font_size / 7.0).max(1.0);
    let mut cursor_x = origin.0;
    let cursor_y = origin.1;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, mask) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (mask >> (4 - rx)) & 1 == 1 {
                    let q = Rect::new(
                        cursor_x + rx as f32 * px,
                        cursor_y + ry as f32 * px,
                        px,
                        px,
                    );
                    push_rect(out, q, color, w, h);
                }
            }
        }
        cursor_x += px * 6.0;
    }
}
