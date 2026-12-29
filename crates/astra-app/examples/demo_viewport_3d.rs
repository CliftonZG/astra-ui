//! Live Demo: Interactive 3D Viewport (`astra-3d` + `OrbitCamera`).
//!
//! Orbit the 3D camera, zoom in/out, switch between shaded and wireframe
//! rendering, or cycle 3D primitives live.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_viewport_3d`

use astra::prelude::*;
use astra::ui_widgets::viewport_3d::{viewport_3d, OrbitCamera};
use astra_3d::{Mesh3D, RenderMode, Scene3D, SceneNode3D, Transform3D, Vec3};
use astra_app::{run_app, AppConfig};
use astra_render::ColorRgba;
use astra_style_layout::Color;

fn build_scene(wireframe: bool, show_sphere: bool) -> Scene3D {
    let mut scene = Scene3D::new();
    let mode = if wireframe {
        RenderMode::Wireframe { line_width: 1.5 }
    } else {
        RenderMode::Shaded
    };

    let mut cube = SceneNode3D::new(
        "CoreCube",
        Mesh3D::cube(1.4, ColorRgba { r: 0.30, g: 0.64, b: 0.98, a: 1.0 }),
    );
    cube.render_mode = mode;
    cube.transform = Transform3D {
        translation: Vec3::new(-0.9, 0.0, 0.0),
        ..Transform3D::default()
    };
    scene.add_node(cube);

    if show_sphere {
        let mut sphere = SceneNode3D::new(
            "OrbitSphere",
            Mesh3D::sphere(0.85, 12, 16, ColorRgba { r: 0.96, g: 0.54, b: 0.28, a: 1.0 }),
        );
        sphere.render_mode = mode;
        sphere.transform = Transform3D {
            translation: Vec3::new(1.1, 0.2, 0.0),
            ..Transform3D::default()
        };
        scene.add_node(sphere);
    }

    scene
}

fn main() {
    let yaw = signal(0.65_f32);
    let pitch = signal(0.35_f32);
    let dist = signal(5.2_f32);
    let wireframe = signal(false);
    let show_sphere = signal(true);

    let cfg = AppConfig::default()
        .title("Astra UI — 3D Viewport & OrbitCamera Demo")
        .size(960.0, 620.0);

    run_app(cfg, move || {
        let y = yaw.get();
        let p = pitch.get();
        let d = dist.get();
        let wf = wireframe.get();
        let sp = show_sphere.get();

        let camera = OrbitCamera {
            yaw: y,
            pitch: p,
            distance: d,
            ..OrbitCamera::default()
        };
        let scene = build_scene(wf, sp);
        let vp = viewport_3d(
            "live_3d_vp",
            900.0,
            450.0,
            Color::rgba(0.07, 0.08, 0.12, 1.0),
            scene,
            camera,
        );

        let controls = HStack::new(8.0)
            .push(
                button("Orbit Left")
                    .style(ButtonStyle::Secondary)
                    .on_click(move || yaw.update(|v| *v -= 0.35)),
            )
            .push(
                button("Orbit Right")
                    .style(ButtonStyle::Secondary)
                    .on_click(move || yaw.update(|v| *v += 0.35)),
            )
            .push(
                button("Pitch Up")
                    .style(ButtonStyle::Ghost)
                    .on_click(move || pitch.update(|v| *v = (*v + 0.2).clamp(-1.2, 1.2))),
            )
            .push(
                button("Pitch Down")
                    .style(ButtonStyle::Ghost)
                    .on_click(move || pitch.update(|v| *v = (*v - 0.2).clamp(-1.2, 1.2))),
            )
            .push(
                button("Zoom In")
                    .style(ButtonStyle::Primary)
                    .on_click(move || dist.update(|v| *v = (*v * 0.85).clamp(2.2, 14.0))),
            )
            .push(
                button("Zoom Out")
                    .style(ButtonStyle::Secondary)
                    .on_click(move || dist.update(|v| *v = (*v * 1.15).clamp(2.2, 14.0))),
            )
            .push(
                button(if wf { "Solid Shaded" } else { "Wireframe" })
                    .style(ButtonStyle::Secondary)
                    .on_click(move || wireframe.update(|v| *v = !*v)),
            )
            .push(
                button(if sp { "Hide Sphere" } else { "Show Sphere" })
                    .style(ButtonStyle::Ghost)
                    .on_click(move || show_sphere.update(|v| *v = !*v)),
            );

        VStack::new(12.0)
            .push(Text::new(format!(
                "Astra 3D Viewport • yaw={y:.2} rad, pitch={p:.2} rad, distance={d:.1}"
            )).font_size(14.0))
            .push(controls)
            .push(vp)
            .pad(16.0)
    });
}
