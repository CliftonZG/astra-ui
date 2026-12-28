//! Safe-Rust 3D math, procedural meshes, and backend-agnostic `DisplayList` scene renderer.
//!
//! `astra-3d` projects 3D scenes directly into [`astra_render::DisplayList`] commands
//! (`FillRect`, `Line`, `Hairline`), so 3D viewports work identically across `wgpu`,
//! Metal, and software renderers with zero unsafe code and zero heavy math dependencies.

#![forbid(unsafe_code)]

pub mod gltf_loader;
pub mod lighting;
pub mod math;
pub mod mesh;
pub mod scene;

pub use gltf_loader::{
    parse_gltf_embedded_json, parse_obj_mesh, GltfMaterialInfo, GltfMeshInfo, GltfNodeInfo,
    GltfSceneInfo, GpuMesh3D, GpuVertex3D,
};
pub use lighting::{
    reflect, schlick_fresnel, shade_surface, EnvironmentMap, LightingEnv, Material3D, PointLight,
    SpotLight,
};
pub use math::{Mat4, Vec3, Vec4};
pub use mesh::{Mesh3D, Vertex3D};
pub use scene::{
    render_scene_to_display_list, Camera3D, DirectionalLight, RenderMode, Scene3D, SceneNode3D,
    Transform3D,
};

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_3};

    use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};

    use super::*;

    const WHITE: ColorRgba = ColorRgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };

    fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn mat4_translation_scale_and_rotations() {
        let t = Mat4::translation(Vec3::new(2.0, -3.0, 4.0));
        let p = t.mul_vec4(Vec4::from_point(Vec3::new(1.0, 1.0, 1.0)));
        assert!(approx_eq(p.x, 3.0, 1e-5));
        assert!(approx_eq(p.y, -2.0, 1e-5));
        assert!(approx_eq(p.z, 5.0, 1e-5));
        assert!(approx_eq(p.w, 1.0, 1e-5));

        let s = Mat4::scale(Vec3::new(2.0, 3.0, 4.0));
        let sp = s.mul_vec4(Vec4::from_point(Vec3::new(1.0, 2.0, 3.0)));
        assert!(approx_eq(sp.x, 2.0, 1e-5));
        assert!(approx_eq(sp.y, 6.0, 1e-5));
        assert!(approx_eq(sp.z, 12.0, 1e-5));

        let rx = Mat4::rotation_x(FRAC_PI_2).mul_vec4(Vec4::from_dir(Vec3::Y));
        assert!(approx_eq(rx.x, 0.0, 1e-5));
        assert!(approx_eq(rx.y, 0.0, 1e-5));
        assert!(approx_eq(rx.z, 1.0, 1e-5));

        let ry = Mat4::rotation_y(FRAC_PI_2).mul_vec4(Vec4::from_dir(Vec3::Z));
        assert!(approx_eq(ry.x, 1.0, 1e-5));
        assert!(approx_eq(ry.y, 0.0, 1e-5));
        assert!(approx_eq(ry.z, 0.0, 1e-5));

        let rz = Mat4::rotation_z(FRAC_PI_2).mul_vec4(Vec4::from_dir(Vec3::X));
        assert!(approx_eq(rz.x, 0.0, 1e-5));
        assert!(approx_eq(rz.y, 1.0, 1e-5));
        assert!(approx_eq(rz.z, 0.0, 1e-5));
    }

    #[test]
    fn camera_look_at_and_perspective_projection() {
        let eye = Vec3::new(0.0, 0.0, 5.0);
        let view = Mat4::look_at(eye, Vec3::ZERO, Vec3::Y);

        let origin_in_view = view.mul_vec4(Vec4::from_point(Vec3::ZERO));
        assert!(approx_eq(origin_in_view.x, 0.0, 1e-5));
        assert!(approx_eq(origin_in_view.y, 0.0, 1e-5));
        assert!(approx_eq(origin_in_view.z, -5.0, 1e-5));

        let proj = Mat4::perspective(FRAC_PI_3, 16.0 / 9.0, 0.1, 100.0);
        let vp = proj * view;
        let rect = Rect::new(10.0, 20.0, 800.0, 450.0);

        let center = vp
            .project_to_rect(Vec3::ZERO, rect)
            .expect("origin should project inside viewport");
        assert!(approx_eq(center.x, 410.0, 1e-3));
        assert!(approx_eq(center.y, 245.0, 1e-3));
        assert!(center.z > -1.0 && center.z < 1.0);

        // Point behind the camera must be rejected.
        assert!(vp.project_to_rect(Vec3::new(0.0, 0.0, 10.0), rect).is_none());

        // Point to the right (+X) projects right of center; point above (+Y) projects above center (smaller screen Y).
        let right = vp
            .project_to_rect(Vec3::new(1.0, 0.0, 0.0), rect)
            .expect("right point projects");
        let up = vp
            .project_to_rect(Vec3::new(0.0, 1.0, 0.0), rect)
            .expect("up point projects");
        assert!(right.x > center.x);
        assert!(up.y < center.y);
    }

    #[test]
    fn procedural_meshes_are_valid_with_unit_outward_normals() {
        let cube = Mesh3D::cube(2.0, WHITE);
        assert!(cube.is_valid());
        assert_eq!(cube.vertices.len(), 24);
        assert_eq!(cube.triangle_count(), 12);
        for v in &cube.vertices {
            assert!(approx_eq(v.normal.length(), 1.0, 1e-5));
            assert!(v.pos.dot(v.normal) > 0.0, "cube normal must point outward");
        }

        let sphere = Mesh3D::sphere(1.5, 10, 16, WHITE);
        assert!(sphere.is_valid());
        assert!(sphere.triangle_count() > 0);
        for v in &sphere.vertices {
            assert!(approx_eq(v.normal.length(), 1.0, 1e-4));
            assert!(v.pos.dot(v.normal) > 0.0, "sphere normal must point outward");
        }

        let grid = Mesh3D::plane_grid(10.0, 8.0, 4, 3, WHITE);
        assert!(grid.is_valid());
        assert_eq!(grid.triangle_count(), 4 * 3 * 2);
        for v in &grid.vertices {
            assert_eq!(v.normal, Vec3::Y);
            assert!(approx_eq(v.pos.y, 0.0, 1e-6));
        }

        let oct = Mesh3D::octahedron(1.0, WHITE);
        assert!(oct.is_valid());
        assert_eq!(oct.triangle_count(), 8);
        for v in &oct.vertices {
            assert!(approx_eq(v.normal.length(), 1.0, 1e-5));
            assert!(v.pos.dot(v.normal) > 0.0, "octahedron normal must point outward");
        }
    }

    #[test]
    fn backface_culling_filters_clockwise_triangles() {
        let rect = Rect::new(0.0, 0.0, 400.0, 300.0);
        let mut scene = Scene3D::new();
        scene.camera.position = Vec3::new(0.0, 0.0, 4.0);
        scene.camera.target = Vec3::ZERO;

        // Front-facing CCW triangle facing +Z (toward camera).
        let front_mesh = Mesh3D::new(
            vec![
                Vertex3D::new(Vec3::new(-1.0, -1.0, 0.0), Vec3::Z, WHITE),
                Vertex3D::new(Vec3::new(1.0, -1.0, 0.0), Vec3::Z, WHITE),
                Vertex3D::new(Vec3::new(0.0, 1.0, 0.0), Vec3::Z, WHITE),
            ],
            vec![0, 1, 2],
        );
        // Same vertices wound CW (back-facing toward camera).
        let back_mesh = Mesh3D::new(front_mesh.vertices.clone(), vec![0, 2, 1]);

        let mut front_node = SceneNode3D::new("front", front_mesh);
        front_node.render_mode = RenderMode::Wireframe { line_width: 1.0 };
        scene.nodes = vec![front_node];

        let mut dl_front = DisplayList::new();
        render_scene_to_display_list(&scene, rect, &mut dl_front);
        let front_lines = dl_front
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::Hairline { .. }))
            .count();
        assert_eq!(front_lines, 3);

        let mut back_node = SceneNode3D::new("back", back_mesh);
        back_node.render_mode = RenderMode::Wireframe { line_width: 1.0 };
        scene.nodes = vec![back_node];

        let mut dl_culled = DisplayList::new();
        render_scene_to_display_list(&scene, rect, &mut dl_culled);
        let culled_lines = dl_culled
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::Hairline { .. }))
            .count();
        assert_eq!(culled_lines, 0, "back-facing triangle must be culled");

        scene.nodes[0].backface_culling = false;
        let mut dl_double_sided = DisplayList::new();
        render_scene_to_display_list(&scene, rect, &mut dl_double_sided);
        let double_sided_lines = dl_double_sided
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::Hairline { .. }))
            .count();
        assert_eq!(double_sided_lines, 3);
    }

    #[test]
    fn painters_algorithm_draws_near_triangles_after_far_triangles() {
        let rect = Rect::new(0.0, 0.0, 320.0, 240.0);
        let mut scene = Scene3D::new();
        scene.camera.position = Vec3::new(0.0, 0.0, 6.0);
        scene.camera.target = Vec3::ZERO;
        scene.ambient_intensity = 1.0;
        scene.ambient_color = WHITE;
        scene.light.intensity = 0.0;

        let red = ColorRgba {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let blue = ColorRgba {
            r: 0.0,
            g: 0.0,
            b: 1.0,
            a: 1.0,
        };

        let make_tri = |z: f32, color: ColorRgba| {
            Mesh3D::new(
                vec![
                    Vertex3D::new(Vec3::new(-1.0, -1.0, z), Vec3::Z, color),
                    Vertex3D::new(Vec3::new(1.0, -1.0, z), Vec3::Z, color),
                    Vertex3D::new(Vec3::new(0.0, 1.0, z), Vec3::Z, color),
                ],
                vec![0, 1, 2],
            )
        };

        // Insert near (red) first, far (blue) second to ensure sorting reorders them.
        let mut near_node = SceneNode3D::new("near", make_tri(1.0, red));
        near_node.render_mode = RenderMode::Wireframe { line_width: 2.0 };
        let mut far_node = SceneNode3D::new("far", make_tri(-2.0, blue));
        far_node.render_mode = RenderMode::Wireframe { line_width: 2.0 };
        scene.add_node(near_node);
        scene.add_node(far_node);

        let mut dl = DisplayList::new();
        render_scene_to_display_list(&scene, rect, &mut dl);

        let line_colors: Vec<ColorRgba> = dl
            .commands
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCommand::Line { color, .. } => Some(*color),
                _ => None,
            })
            .collect();
        assert_eq!(line_colors.len(), 6);
        assert_eq!(line_colors[0], blue, "far triangle must be drawn first");
        assert_eq!(line_colors[5], red, "near triangle must be drawn last");
    }

    #[test]
    fn full_scene_emits_non_empty_display_list_across_render_modes() {
        let rect = Rect::new(0.0, 0.0, 640.0, 480.0);
        let mut scene = Scene3D::new();
        scene.background = Some(ColorRgba {
            r: 0.06,
            g: 0.08,
            b: 0.12,
            a: 1.0,
        });

        let mut cube = SceneNode3D::new(
            "cube",
            Mesh3D::cube(
                1.2,
                ColorRgba {
                    r: 0.3,
                    g: 0.6,
                    b: 0.95,
                    a: 1.0,
                },
            ),
        );
        cube.transform.translation = Vec3::new(-1.2, 0.0, 0.0);
        cube.transform.rotation = Vec3::new(0.3, 0.6, 0.0);
        cube.render_mode = RenderMode::ShadedWireframe {
            wire_color: WHITE,
            line_width: 1.0,
        };

        let mut sphere = SceneNode3D::new(
            "sphere",
            Mesh3D::sphere(
                0.8,
                8,
                12,
                ColorRgba {
                    r: 0.9,
                    g: 0.4,
                    b: 0.3,
                    a: 1.0,
                },
            ),
        );
        sphere.transform.translation = Vec3::new(1.3, 0.2, 0.0);
        sphere.render_mode = RenderMode::Shaded;

        let mut grid = SceneNode3D::new(
            "grid",
            Mesh3D::plane_grid(
                6.0,
                6.0,
                4,
                4,
                ColorRgba {
                    r: 0.4,
                    g: 0.5,
                    b: 0.6,
                    a: 1.0,
                },
            ),
        );
        grid.transform.translation = Vec3::new(0.0, -1.2, 0.0);
        grid.render_mode = RenderMode::Wireframe { line_width: 1.5 };

        scene.add_node(cube);
        scene.add_node(sphere);
        scene.add_node(grid);

        let mut dl = DisplayList::new();
        render_scene_to_display_list(&scene, rect, &mut dl);

        assert!(!dl.is_empty());
        assert!(matches!(dl.commands.first(), Some(DrawCommand::PushClip { .. })));
        assert!(matches!(dl.commands.last(), Some(DrawCommand::PopClip)));
        assert!(dl
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::FillRect { .. })));
        assert!(dl
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::Hairline { .. })));
        assert!(dl
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::Line { .. })));
    }

    #[test]
    fn lambertian_lighting_shades_lit_face_brighter_than_unlit_face() {
        let rect = Rect::new(0.0, 0.0, 320.0, 240.0);
        let mut scene = Scene3D::new();
        scene.camera.position = Vec3::new(0.0, 0.0, 5.0);
        scene.camera.target = Vec3::ZERO;
        scene.ambient_color = WHITE;
        scene.ambient_intensity = 0.2;
        scene.light = DirectionalLight {
            direction: Vec3::new(0.0, 0.0, -1.0), // shining toward -Z, so +Z faces are directly lit
            color: WHITE,
            intensity: 0.8,
        };

        let make_face = |normal: Vec3| {
            let mesh = Mesh3D::new(
                vec![
                    Vertex3D::new(Vec3::new(-1.0, -1.0, 0.0), normal, WHITE),
                    Vertex3D::new(Vec3::new(1.0, -1.0, 0.0), normal, WHITE),
                    Vertex3D::new(Vec3::new(0.0, 1.0, 0.0), normal, WHITE),
                ],
                vec![0, 1, 2],
            );
            let mut node = SceneNode3D::new("face", mesh);
            node.render_mode = RenderMode::Wireframe { line_width: 1.0 };
            node
        };

        scene.nodes = vec![make_face(Vec3::Z)];
        let mut dl_lit = DisplayList::new();
        render_scene_to_display_list(&scene, rect, &mut dl_lit);
        let lit_r = dl_lit
            .commands
            .iter()
            .find_map(|c| match c {
                DrawCommand::Hairline { color, .. } => Some(color.r),
                _ => None,
            })
            .expect("lit face draws hairline");

        scene.nodes = vec![make_face(-Vec3::Z)];
        let mut dl_dark = DisplayList::new();
        render_scene_to_display_list(&scene, rect, &mut dl_dark);
        let dark_r = dl_dark
            .commands
            .iter()
            .find_map(|c| match c {
                DrawCommand::Hairline { color, .. } => Some(color.r),
                _ => None,
            })
            .expect("unlit face draws hairline");

        assert!(approx_eq(lit_r, 1.0, 1e-4));
        assert!(approx_eq(dark_r, 0.2, 1e-4));
        assert!(lit_r > dark_r);
    }

    #[test]
    fn scene_renders_with_material_point_light_and_environment_map() {
        let rect = Rect::new(0.0, 0.0, 320.0, 240.0);
        let mut scene = Scene3D::new();
        scene.environment = Some(EnvironmentMap::studio());
        scene.add_point_light(PointLight::new(
            Vec3::new(2.0, 3.0, 4.0),
            WHITE,
            1.4,
            12.0,
        ));
        let sphere = SceneNode3D::new("chrome_sphere", Mesh3D::sphere(1.0, 8, 12, WHITE))
            .with_material(Material3D::chrome(ColorRgba {
                r: 0.75,
                g: 0.85,
                b: 0.98,
                a: 1.0,
            }));
        scene.add_node(sphere);

        let mut dl = DisplayList::new();
        render_scene_to_display_list(&scene, rect, &mut dl);
        assert!(dl
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::FillRect { .. })));
    }
}
