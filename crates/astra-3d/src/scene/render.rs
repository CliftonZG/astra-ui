use super::{RenderMode, Scene3D, SceneNode3D};
use crate::lighting::{shade_surface, Material3D};
use crate::math::{Mat4, Vec3, Vec4};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};

struct ProjectedTriangle {
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    avg_depth: f32,
    shaded_color: ColorRgba,
    render_mode: RenderMode,
}

/// Renders `scene` into `dl` within the logical screen viewport `rect`.
pub fn render_scene_to_display_list(scene: &Scene3D, rect: Rect, dl: &mut DisplayList) {
    if rect.is_empty() || !rect.width.is_finite() || !rect.height.is_finite() {
        return;
    }

    dl.push(DrawCommand::PushClip { rect });
    if let Some(bg) = scene.background {
        dl.push(DrawCommand::FillRect { rect, color: bg });
    }

    let vp = scene.camera.view_projection(rect.width / rect.height);
    let to_light = scene.light.to_light();
    let mut triangles = Vec::new();

    for node in &scene.nodes {
        if node.visible {
            collect_node_triangles(scene, node, vp, to_light, rect, &mut triangles);
        }
    }

    // Painter's algorithm: sort farthest NDC depth first.
    triangles.sort_by(|a, b| b.avg_depth.total_cmp(&a.avg_depth));

    for tri in &triangles {
        emit_triangle(tri, rect, dl);
    }
    dl.push(DrawCommand::PopClip);
}

fn collect_node_triangles(
    scene: &Scene3D,
    node: &SceneNode3D,
    vp: Mat4,
    to_light: Vec3,
    rect: Rect,
    out: &mut Vec<ProjectedTriangle>,
) {
    let model = node.transform.to_mat4();
    let mvp = vp * model;
    let verts = &node.mesh.vertices;
    let advanced = scene.uses_advanced_lighting(node);
    let lighting = scene.lighting_env();

    for idx in node.mesh.indices.as_chunks::<3>().0 {
        let (Some(v0), Some(v1), Some(v2)) = (
            verts.get(idx[0] as usize),
            verts.get(idx[1] as usize),
            verts.get(idx[2] as usize),
        ) else {
            continue;
        };

        let (Some(p0), Some(p1), Some(p2)) = (
            mvp.project_to_rect(v0.pos, rect),
            mvp.project_to_rect(v1.pos, rect),
            mvp.project_to_rect(v2.pos, rect),
        ) else {
            continue;
        };

        // Screen Y points downward, so CCW front faces have negative 2D signed area.
        let signed_area = (p1.x - p0.x) * (p2.y - p0.y) - (p1.y - p0.y) * (p2.x - p0.x);
        if node.backface_culling && signed_area >= 0.0 {
            continue;
        }

        let avg_local_normal = (v0.normal + v1.normal + v2.normal).normalize();
        let world_normal = node.transform.transform_normal(avg_local_normal);
        let base_color = average_color(v0.color, v1.color, v2.color);
        let shaded_color = if advanced {
            let local_centroid = (v0.pos + v1.pos + v2.pos) / 3.0;
            let world_pos = model.mul_vec4(Vec4::from_point(local_centroid)).truncate();
            let material = node.material.unwrap_or_else(|| Material3D::matte(base_color));
            shade_surface(
                world_pos,
                world_normal,
                scene.camera.position,
                &material,
                &lighting,
            )
        } else {
            shade_lambert(scene, base_color, world_normal, to_light)
        };

        out.push(ProjectedTriangle {
            p0,
            p1,
            p2,
            avg_depth: (p0.z + p1.z + p2.z) / 3.0,
            shaded_color,
            render_mode: node.render_mode,
        });
    }
}

fn shade_lambert(
    scene: &Scene3D,
    base: ColorRgba,
    world_normal: Vec3,
    to_light: Vec3,
) -> ColorRgba {
    let ndotl = world_normal.dot(to_light).max(0.0);
    let diffuse_scale = scene.light.intensity.max(0.0) * ndotl;
    let ambient_scale = scene.ambient_intensity.max(0.0);

    let light_r = scene.ambient_color.r * ambient_scale + scene.light.color.r * diffuse_scale;
    let light_g = scene.ambient_color.g * ambient_scale + scene.light.color.g * diffuse_scale;
    let light_b = scene.ambient_color.b * ambient_scale + scene.light.color.b * diffuse_scale;

    ColorRgba {
        r: (base.r * light_r).clamp(0.0, 1.0),
        g: (base.g * light_g).clamp(0.0, 1.0),
        b: (base.b * light_b).clamp(0.0, 1.0),
        a: base.a.clamp(0.0, 1.0),
    }
}

fn emit_triangle(tri: &ProjectedTriangle, clip: Rect, dl: &mut DisplayList) {
    match tri.render_mode {
        RenderMode::Shaded => {
            rasterize_filled_triangle(tri.p0, tri.p1, tri.p2, tri.shaded_color, clip, dl);
        }
        RenderMode::Wireframe { line_width } => {
            emit_wireframe_edges(tri.p0, tri.p1, tri.p2, line_width, tri.shaded_color, dl);
        }
        RenderMode::ShadedWireframe {
            wire_color,
            line_width,
        } => {
            rasterize_filled_triangle(tri.p0, tri.p1, tri.p2, tri.shaded_color, clip, dl);
            emit_wireframe_edges(tri.p0, tri.p1, tri.p2, line_width, wire_color, dl);
        }
    }
}

fn emit_wireframe_edges(
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    line_width: f32,
    color: ColorRgba,
    dl: &mut DisplayList,
) {
    let edges = [(p0, p1), (p1, p2), (p2, p0)];
    for (a, b) in edges {
        if line_width <= 1.0 {
            dl.push(DrawCommand::Hairline {
                x0: a.x,
                y0: a.y,
                x1: b.x,
                y1: b.y,
                color,
            });
        } else {
            dl.push(DrawCommand::Line {
                start: (a.x, a.y),
                end: (b.x, b.y),
                width: line_width,
                color,
            });
        }
    }
}

/// Scanline-fills a 2D triangle using horizontal `DrawCommand::FillRect` strips.
fn rasterize_filled_triangle(
    a: Vec3,
    b: Vec3,
    c: Vec3,
    color: ColorRgba,
    clip: Rect,
    dl: &mut DisplayList,
) {
    let mut pts = [(a.x, a.y), (b.x, b.y), (c.x, c.y)];
    pts.sort_by(|u, v| u.1.total_cmp(&v.1));
    let [v0, v1, v2] = pts;

    let total_height = v2.1 - v0.1;
    if total_height < 0.5 {
        return;
    }

    let step = 2.0_f32;
    let y_start = v0.1.max(clip.y).floor();
    let y_end = v2.1.min(clip.y + clip.height).ceil();
    if y_end <= y_start {
        return;
    }

    let mut y = y_start;
    while y < y_end {
        let sample_y = (y + step * 0.5).clamp(v0.1, v2.1);
        let x_long = edge_x_at_y(v0, v2, sample_y);
        let x_short = if sample_y < v1.1 {
            edge_x_at_y(v0, v1, sample_y)
        } else {
            edge_x_at_y(v1, v2, sample_y)
        };
        let min_x = x_long.min(x_short).max(clip.x);
        let max_x = x_long.max(x_short).min(clip.x + clip.width);
        let span_w = max_x - min_x;
        if span_w >= 0.5 {
            dl.push(DrawCommand::FillRect {
                rect: Rect::new(min_x, y, span_w, step.min(y_end - y)),
                color,
            });
        }
        y += step;
    }
}

fn edge_x_at_y(p0: (f32, f32), p1: (f32, f32), y: f32) -> f32 {
    let dy = p1.1 - p0.1;
    if dy.abs() < 1e-5 {
        return p0.0;
    }
    let t = ((y - p0.1) / dy).clamp(0.0, 1.0);
    p0.0 + (p1.0 - p0.0) * t
}

fn average_color(a: ColorRgba, b: ColorRgba, c: ColorRgba) -> ColorRgba {
    ColorRgba {
        r: (a.r + b.r + c.r) / 3.0,
        g: (a.g + b.g + c.g) / 3.0,
        b: (a.b + b.b + c.b) / 3.0,
        a: (a.a + b.a + c.a) / 3.0,
    }
}
