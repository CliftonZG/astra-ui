//! 3D scene graph and backend-agnostic software-projected `DisplayList` renderer.
//!
//! [`render_scene_to_display_list`] projects 3D meshes through a perspective camera,
//! applies back-face culling, sorts triangles back-to-front (painter's algorithm),
//! shades faces with Lambertian + ambient lighting, and emits standard 2D
//! [`astra_render::DrawCommand`] primitives (`FillRect`, `Line`, `Hairline`) so
//! the output works identically on `wgpu`, Metal, and software backends.

use std::f32::consts::FRAC_PI_3;

use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};

use crate::lighting::{
    shade_surface, EnvironmentMap, LightingEnv, Material3D, PointLight, SpotLight,
};
use crate::math::{Mat4, Vec3, Vec4};
use crate::mesh::Mesh3D;

/// Perspective 3D camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera3D {
    pub position: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub fov_y_radians: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for Camera3D {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 2.0, 5.0),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y_radians: FRAC_PI_3,
            near: 0.1,
            far: 100.0,
        }
    }
}

impl Camera3D {
    #[must_use]
    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_at(self.position, self.target, self.up)
    }

    #[must_use]
    pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
        Mat4::perspective(self.fov_y_radians, aspect, self.near, self.far)
    }

    #[must_use]
    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        self.projection_matrix(aspect) * self.view_matrix()
    }
}

/// Infinite directional light source.
///
/// `direction` is the vector along which light rays travel (e.g. `(0.0, -1.0, 0.0)`
/// shines straight down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DirectionalLight {
    pub direction: Vec3,
    pub color: ColorRgba,
    pub intensity: f32,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self {
            direction: Vec3::new(-0.4, -0.8, -0.5).normalize(),
            color: ColorRgba {
                r: 1.0,
                g: 0.98,
                b: 0.94,
                a: 1.0,
            },
            intensity: 0.85,
        }
    }
}

impl DirectionalLight {
    /// Unit vector pointing from a shaded surface toward the light source.
    #[must_use]
    pub fn to_light(&self) -> Vec3 {
        (-self.direction).normalize()
    }
}

/// Position, Euler XYZ rotation (radians), and non-uniform scale of a 3D node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform3D {
    pub translation: Vec3,
    pub rotation: Vec3,
    pub scale: Vec3,
}

impl Default for Transform3D {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Vec3::ZERO,
            scale: Vec3::ONE,
        }
    }
}

impl Transform3D {
    #[must_use]
    pub fn rotation_matrix(&self) -> Mat4 {
        Mat4::rotation_z(self.rotation.z)
            * Mat4::rotation_y(self.rotation.y)
            * Mat4::rotation_x(self.rotation.x)
    }

    #[must_use]
    pub fn to_mat4(&self) -> Mat4 {
        Mat4::translation(self.translation) * self.rotation_matrix() * Mat4::scale(self.scale)
    }

    /// Transforms a local-space surface normal into world space using inverse-scale + rotation.
    #[must_use]
    pub fn transform_normal(&self, normal: Vec3) -> Vec3 {
        let inv_scale = Vec3::new(
            safe_recip(self.scale.x),
            safe_recip(self.scale.y),
            safe_recip(self.scale.z),
        );
        let scaled = Vec3::new(
            normal.x * inv_scale.x,
            normal.y * inv_scale.y,
            normal.z * inv_scale.z,
        );
        self.rotation_matrix()
            .mul_vec4(Vec4::from_dir(scaled))
            .truncate()
            .normalize()
    }
}

/// Surface rendering style for a [`SceneNode3D`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RenderMode {
    /// Scanline-filled triangles using [`DrawCommand::FillRect`].
    Shaded,
    /// Wireframe edges using [`DrawCommand::Hairline`] or [`DrawCommand::Line`].
    Wireframe { line_width: f32 },
    /// Shaded fill with crisp wireframe edge overlay.
    ShadedWireframe {
        wire_color: ColorRgba,
        line_width: f32,
    },
}

impl Default for RenderMode {
    fn default() -> Self {
        Self::ShadedWireframe {
            wire_color: ColorRgba {
                r: 0.08,
                g: 0.1,
                b: 0.14,
                a: 0.65,
            },
            line_width: 1.0,
        }
    }
}

/// A renderable mesh instance in a [`Scene3D`].
#[derive(Debug, Clone, PartialEq)]
pub struct SceneNode3D {
    pub name: String,
    pub mesh: Mesh3D,
    pub transform: Transform3D,
    pub render_mode: RenderMode,
    pub material: Option<Material3D>,
    pub backface_culling: bool,
    pub visible: bool,
}

impl SceneNode3D {
    #[must_use]
    pub fn new(name: impl Into<String>, mesh: Mesh3D) -> Self {
        Self {
            name: name.into(),
            mesh,
            transform: Transform3D::default(),
            render_mode: RenderMode::default(),
            material: None,
            backface_culling: true,
            visible: true,
        }
    }

    #[must_use]
    pub fn with_material(mut self, material: Material3D) -> Self {
        self.material = Some(material);
        self
    }
}

/// A self-contained 3D scene with camera, lighting, optional backdrop, and mesh nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene3D {
    pub camera: Camera3D,
    pub light: DirectionalLight,
    pub point_lights: Vec<PointLight>,
    pub spot_lights: Vec<SpotLight>,
    pub environment: Option<EnvironmentMap>,
    pub ambient_color: ColorRgba,
    pub ambient_intensity: f32,
    pub background: Option<ColorRgba>,
    pub nodes: Vec<SceneNode3D>,
}

impl Default for Scene3D {
    fn default() -> Self {
        Self {
            camera: Camera3D::default(),
            light: DirectionalLight::default(),
            point_lights: Vec::new(),
            spot_lights: Vec::new(),
            environment: None,
            ambient_color: ColorRgba {
                r: 0.75,
                g: 0.82,
                b: 0.95,
                a: 1.0,
            },
            ambient_intensity: 0.28,
            background: None,
            nodes: Vec::new(),
        }
    }
}

impl Scene3D {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(&mut self, node: SceneNode3D) {
        self.nodes.push(node);
    }

    pub fn add_point_light(&mut self, light: PointLight) {
        self.point_lights.push(light);
    }

    pub fn add_spot_light(&mut self, light: SpotLight) {
        self.spot_lights.push(light);
    }

    #[must_use]
    pub fn lighting_env(&self) -> LightingEnv<'_> {
        LightingEnv {
            ambient_color: self.ambient_color,
            ambient_intensity: self.ambient_intensity,
            directional: Some(&self.light),
            point_lights: &self.point_lights,
            spot_lights: &self.spot_lights,
            environment: self.environment.as_ref(),
        }
    }

    fn uses_advanced_lighting(&self, node: &SceneNode3D) -> bool {
        node.material.is_some()
            || !self.point_lights.is_empty()
            || !self.spot_lights.is_empty()
            || self.environment.is_some()
    }
}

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

    for idx in node.mesh.indices.chunks_exact(3) {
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

fn safe_recip(v: f32) -> f32 {
    if v.abs() > 1e-6 {
        1.0 / v
    } else {
        0.0
    }
}
