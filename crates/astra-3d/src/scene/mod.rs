//! 3D scene graph and backend-agnostic software-projected `DisplayList` renderer.
//!
//! [`render_scene_to_display_list`] projects 3D meshes through a perspective camera,
//! applies back-face culling, sorts triangles back-to-front (painter's algorithm),
//! shades faces with Lambertian + ambient lighting, and emits standard 2D
//! [`astra_render::DrawCommand`] primitives (`FillRect`, `Line`, `Hairline`) so
//! the output works identically on `wgpu`, Metal, and software backends.


mod render;
pub use render::*;


use std::f32::consts::FRAC_PI_3;

use astra_render::ColorRgba;

use crate::lighting::{
    EnvironmentMap, LightingEnv, Material3D, PointLight, SpotLight,
};
use crate::math::{Mat4, Vec3, Vec4};
use crate::mesh::Mesh3D;

pub(super) fn safe_recip(v: f32) -> f32 {
    if v.abs() > 1e-6 {
        1.0 / v
    } else {
        0.0
    }
}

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
    /// Scanline-filled triangles using [`astra_render::DrawCommand::FillRect`].
    Shaded,
    /// Wireframe edges using [`astra_render::DrawCommand::Hairline`] or [`astra_render::DrawCommand::Line`].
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

