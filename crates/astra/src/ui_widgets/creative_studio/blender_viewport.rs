//! Blender-class 3D Studio GUI:
//! - 3D Transform Gizmo (`Translate`, `Rotate`, `Scale`) with axis hit-testing
//! - Shader / Geometry Node Graph Editor with cubic Bezier wire rendering
//! - Keyframe Dope Sheet & Interpolation Track painter

use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::VectorPath;
use astra_style_layout::{Color, ThemeTokens};

/// Active 3D viewport manipulation gizmo mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GizmoMode {
    #[default]
    Translate,
    Rotate,
    Scale,
}

/// Interactive axis handle on a 3D transform gizmo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoAxis {
    X,
    Y,
    Z,
    Uniform,
}

/// Paints a Blender-style RGB (X/Y/Z) 3D Transform Gizmo at screen point `(cx, cy)`.
pub fn paint_transform_gizmo(
    ctx: &mut DrawCtx<'_>,
    cx: f32,
    cy: f32,
    arm_len: f32,
    mode: GizmoMode,
    active_axis: Option<GizmoAxis>,
) {
    let x_col = if active_axis == Some(GizmoAxis::X) {
        Color::rgba(1.0, 0.92, 0.35, 1.0)
    } else {
        Color::rgba(0.95, 0.28, 0.32, 1.0)
    };
    let y_col = if active_axis == Some(GizmoAxis::Y) {
        Color::rgba(1.0, 0.92, 0.35, 1.0)
    } else {
        Color::rgba(0.28, 0.86, 0.44, 1.0)
    };
    let z_col = if active_axis == Some(GizmoAxis::Z) {
        Color::rgba(1.0, 0.92, 0.35, 1.0)
    } else {
        Color::rgba(0.28, 0.56, 0.98, 1.0)
    };

    match mode {
        GizmoMode::Translate => {
            ctx.arrow(cx, cy, cx + arm_len, cy, 2.5, x_col);
            ctx.arrow(cx, cy, cx, cy - arm_len, 2.5, y_col);
            ctx.arrow(cx, cy, cx - arm_len * 0.62, cy + arm_len * 0.52, 2.5, z_col);
        }
        GizmoMode::Scale => {
            ctx.line(cx, cy, cx + arm_len, cy, 2.5, x_col);
            ctx.rounded_rect(cx + arm_len - 4.0, cy - 4.0, 8.0, 8.0, 1.5, x_col);
            ctx.line(cx, cy, cx, cy - arm_len, 2.5, y_col);
            ctx.rounded_rect(cx - 4.0, cy - arm_len - 4.0, 8.0, 8.0, 1.5, y_col);
            let (zx, zy) = (cx - arm_len * 0.62, cy + arm_len * 0.52);
            ctx.line(cx, cy, zx, zy, 2.5, z_col);
            ctx.rounded_rect(zx - 4.0, zy - 4.0, 8.0, 8.0, 1.5, z_col);
        }
        GizmoMode::Rotate => {
            for (r_scale, col) in [(1.0, x_col), (0.82, y_col), (0.64, z_col)] {
                let mut ring = VectorPath::new();
                let r = arm_len * r_scale;
                for i in 0..=24 {
                    let a = (i as f32 / 24.0) * std::f32::consts::TAU;
                    let px = cx + r * a.cos();
                    let py = cy + r * a.sin();
                    if i == 0 { ring.move_to(px, py); } else { ring.line_to(px, py); }
                }
                ctx.path_stroke(&ring, 2.0, col);
            }
        }
    }
    ctx.circle(cx, cy, 5.0, Color::rgba(0.95, 0.95, 0.98, 0.95));
}

/// Hit-tests pointer `(px, py)` against the gizmo's X/Y/Z axis endpoints.
#[must_use]
pub fn hit_test_gizmo_axis(cx: f32, cy: f32, arm_len: f32, px: f32, py: f32) -> Option<GizmoAxis> {
    let near = |ax: f32, ay: f32| ((px - ax).powi(2) + (py - ay).powi(2)).sqrt() <= 14.0;
    if near(cx, cy) {
        return Some(GizmoAxis::Uniform);
    }
    if near(cx + arm_len, cy) {
        return Some(GizmoAxis::X);
    }
    if near(cx, cy - arm_len) {
        return Some(GizmoAxis::Y);
    }
    if near(cx - arm_len * 0.62, cy + arm_len * 0.52) {
        return Some(GizmoAxis::Z);
    }
    None
}

// ---------------------------------------------------------------------------
// Shader / Geometry Node Graph Editor
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeSocketType {
    Float,
    Vec3,
    Color,
    Shader,
    Geometry,
}

impl NodeSocketType {
    #[must_use]
    pub const fn color(self) -> Color {
        match self {
            Self::Float => Color::rgba(0.65, 0.68, 0.72, 1.0),
            Self::Vec3 => Color::rgba(0.45, 0.45, 0.95, 1.0),
            Self::Color => Color::rgba(0.95, 0.80, 0.24, 1.0),
            Self::Shader => Color::rgba(0.28, 0.82, 0.44, 1.0),
            Self::Geometry => Color::rgba(0.20, 0.86, 0.72, 1.0),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ShaderNode {
    pub id: u64,
    pub title: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub inputs: Vec<(String, NodeSocketType)>,
    pub outputs: Vec<(String, NodeSocketType)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeWire {
    pub from_node: u64,
    pub from_output: usize,
    pub to_node: u64,
    pub to_input: usize,
}

/// Paints a Blender-style Shader / Geometry Node Graph with cubic Bezier noodles.
pub fn paint_shader_node_graph(
    ctx: &mut DrawCtx<'_>,
    nodes: &[ShaderNode],
    wires: &[NodeWire],
    theme: &ThemeTokens,
) {
    ctx.clear(theme.background, 8.0);
    let socket_pos = |node: &ShaderNode, is_output: bool, idx: usize| -> (f32, f32) {
        let sx = if is_output { node.x + node.width } else { node.x };
        let sy = node.y + 34.0 + (idx as f32) * 20.0;
        (sx, sy)
    };

    for w in wires {
        let (Some(src), Some(dst)) = (
            nodes.iter().find(|n| n.id == w.from_node),
            nodes.iter().find(|n| n.id == w.to_node),
        ) else {
            continue;
        };
        let (x0, y0) = socket_pos(src, true, w.from_output);
        let (x1, y1) = socket_pos(dst, false, w.to_input);
        let bend = ((x1 - x0).abs() * 0.45).clamp(24.0, 120.0);
        let mut p = VectorPath::new();
        p.move_to(x0, y0).cubic_to(x0 + bend, y0, x1 - bend, y1, x1, y1);
        let col = src
            .outputs
            .get(w.from_output)
            .map_or(theme.accent, |(_, t)| t.color());
        ctx.path_stroke(&p, 2.2, col);
    }

    for node in nodes {
        let rows = node.inputs.len().max(node.outputs.len()).max(1);
        let h = 34.0 + (rows as f32) * 20.0 + 10.0;
        ctx.rounded_rect(node.x, node.y, node.width, h, 8.0, theme.surface);
        ctx.rounded_rect(node.x, node.y, node.width, 22.0, 8.0, theme.accent);
        ctx.text(node.x + 8.0, node.y + 4.0, node.width - 16.0, 16.0, node.title.clone(), 11.5, theme.foreground);

        for (i, (label, ty)) in node.inputs.iter().enumerate() {
            let (sx, sy) = socket_pos(node, false, i);
            ctx.circle(sx, sy, 4.5, ty.color());
            ctx.text(sx + 8.0, sy - 6.0, node.width * 0.5, 14.0, label.clone(), 10.5, theme.foreground);
        }
        for (i, (label, ty)) in node.outputs.iter().enumerate() {
            let (sx, sy) = socket_pos(node, true, i);
            ctx.circle(sx, sy, 4.5, ty.color());
            ctx.text(sx - 64.0, sy - 6.0, 56.0, 14.0, label.clone(), 10.5, theme.foreground);
        }
    }
}

// ---------------------------------------------------------------------------
// Keyframe Dope Sheet
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyframeInterp {
    Constant,
    Linear,
    Bezier,
}

#[derive(Debug, Clone)]
pub struct DopeTrack {
    pub name: String,
    pub keyframes: Vec<(u32, KeyframeInterp)>,
}

/// Paints a Blender-style Keyframe Dope Sheet with frame playhead & diamond markers.
pub fn paint_dope_sheet(
    ctx: &mut DrawCtx<'_>,
    tracks: &[DopeTrack],
    current_frame: u32,
    total_frames: u32,
    theme: &ThemeTokens,
) {
    ctx.clear(theme.background, 6.0);
    let label_w = 110.0;
    let timeline_w = (ctx.rect.width - label_w - 12.0).max(40.0);
    let max_f = total_frames.max(1) as f32;

    for (row, track) in tracks.iter().enumerate() {
        let y = 26.0 + (row as f32) * 24.0;
        ctx.text(8.0, y - 6.0, label_w - 12.0, 16.0, track.name.clone(), 11.0, theme.foreground);
        ctx.hairline(label_w, y, label_w + timeline_w, y, theme.surface);
        for &(frame, interp) in &track.keyframes {
            let x = label_w + ((frame as f32) / max_f).clamp(0.0, 1.0) * timeline_w;
            let col = match interp {
                KeyframeInterp::Constant => Color::rgba(0.95, 0.35, 0.35, 1.0),
                KeyframeInterp::Linear => Color::rgba(0.35, 0.78, 0.98, 1.0),
                KeyframeInterp::Bezier => Color::rgba(0.98, 0.76, 0.22, 1.0),
            };
            ctx.circle(x, y, 4.5, col);
        }
    }

    let playhead_x = label_w + ((current_frame as f32) / max_f).clamp(0.0, 1.0) * timeline_w;
    ctx.line(playhead_x, 0.0, playhead_x, ctx.rect.height, 2.0, theme.accent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{DisplayList, Rect};

    #[test]
    fn blender_gizmo_shader_graph_and_dope_sheet() {
        let theme = ThemeTokens::dark();
        assert_eq!(hit_test_gizmo_axis(100.0, 100.0, 60.0, 160.0, 100.0), Some(GizmoAxis::X));
        assert_eq!(hit_test_gizmo_axis(100.0, 100.0, 60.0, 100.0, 40.0), Some(GizmoAxis::Y));

        let nodes = vec![
            ShaderNode {
                id: 1,
                title: "Noise Texture".into(),
                x: 20.0,
                y: 30.0,
                width: 140.0,
                inputs: vec![("Scale".into(), NodeSocketType::Float)],
                outputs: vec![("Color".into(), NodeSocketType::Color)],
            },
            ShaderNode {
                id: 2,
                title: "Principled BSDF".into(),
                x: 220.0,
                y: 30.0,
                width: 150.0,
                inputs: vec![("Base Color".into(), NodeSocketType::Color)],
                outputs: vec![("BSDF".into(), NodeSocketType::Shader)],
            },
        ];
        let wires = vec![NodeWire { from_node: 1, from_output: 0, to_node: 2, to_input: 0 }];
        let tracks = vec![DopeTrack {
            name: "Camera.LocX".into(),
            keyframes: vec![(0, KeyframeInterp::Bezier), (45, KeyframeInterp::Linear), (90, KeyframeInterp::Constant)],
        }];

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 500.0, 260.0), &mut dl, None);
            paint_shader_node_graph(&mut ctx, &nodes, &wires, &theme);
            paint_transform_gizmo(&mut ctx, 420.0, 120.0, 50.0, GizmoMode::Translate, Some(GizmoAxis::X));
            paint_dope_sheet(&mut ctx, &tracks, 30, 120, &theme);
        }
        assert!(!dl.is_empty());
    }
}
