//! First-class 3D viewport widget bridging [`astra_3d`] into Astra's declarative layout tree
//! with an interactive [`OrbitCamera`] controller.

use crate::ui_widgets::canvas_paint::canvas_view;
use astra_3d::{render_scene_to_display_list, Camera3D, Scene3D, Vec3};
use astra_render::{ColorRgba, DrawCommand};
use astra_style_layout::Color;
use astra_widgets::Canvas;

/// Interactive spherical orbit camera around `target` (drag to orbit, scroll to zoom).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCamera {
    pub target: Vec3,
    /// Azimuth angle around Y axis (radians).
    pub yaw: f32,
    /// Elevation angle above XZ plane (radians, clamped away from poles).
    pub pitch: f32,
    pub distance: f32,
    pub fov_y: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            yaw: 0.65,
            pitch: 0.45,
            distance: 5.0,
            fov_y: std::f32::consts::FRAC_PI_3,
            near: 0.1,
            far: 200.0,
        }
    }
}

impl OrbitCamera {
    /// Applies a pointer drag delta `(dx, dy)` in pixels to orbit around `target`.
    pub fn orbit_drag(&mut self, dx: f32, dy: f32, sensitivity: f32) {
        self.yaw -= dx * sensitivity;
        self.pitch = (self.pitch + dy * sensitivity).clamp(-1.48, 1.48);
    }

    /// Zooms closer or farther by multiplicative `factor`.
    pub fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance * factor).clamp(0.4, 150.0);
    }

    /// Computes the camera eye position in 3D world space.
    #[must_use]
    pub fn eye(&self) -> Vec3 {
        let cp = self.pitch.cos();
        Vec3::new(
            self.target.x + self.distance * cp * self.yaw.sin(),
            self.target.y + self.distance * self.pitch.sin(),
            self.target.z + self.distance * cp * self.yaw.cos(),
        )
    }

    /// Converts into an [`astra_3d::Camera3D`] ready for `render_scene_to_display_list`.
    #[must_use]
    pub fn to_camera3d(&self) -> Camera3D {
        Camera3D {
            position: self.eye(),
            target: self.target,
            up: Vec3::Y,
            fov_y_radians: self.fov_y,
            near: self.near,
            far: self.far,
        }
    }
}

/// Declarative 3D viewport widget that renders an [`astra_3d::Scene3D`] directly inside
/// Astra's Flexbox layout across wgpu, Metal, and software renderers.
#[must_use]
pub fn viewport_3d(
    name: impl Into<String>,
    width: f32,
    height: f32,
    background: Color,
    mut scene: Scene3D,
    camera: OrbitCamera,
) -> Canvas {
    scene.camera = camera.to_camera3d();
    let bg = ColorRgba {
        r: background.r,
        g: background.g,
        b: background.b,
        a: background.a,
    };
    canvas_view(name, width, height, move |rect, dl| {
        dl.push(DrawCommand::RoundedRect {
            rect,
            radius: 10.0,
            color: bg,
        });
        render_scene_to_display_list(&scene, rect, dl);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_camera_clamps_pitch_and_updates_eye_distance() {
        let mut cam = OrbitCamera::default();
        cam.orbit_drag(100.0, 5000.0, 0.01);
        assert!(cam.pitch <= 1.48);
        cam.zoom(0.5);
        assert!((cam.distance - 2.5).abs() < 1e-5);
        let eye = cam.eye();
        let dist = (eye.x * eye.x + eye.y * eye.y + eye.z * eye.z).sqrt();
        assert!((dist - 2.5).abs() < 1e-3);
    }
}
