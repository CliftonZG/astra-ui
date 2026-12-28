use super::*;
use crate::{AstraApp, Constraints, StyleSheet, ThemeTokens};

fn mount<V: View>(build: impl FnOnce() -> V) -> DisplayList {
    clear_canvas_painters();
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let mut next_id = 1;
    let node = build().into_node(&mut next_id);
    app.mount_view_node(
        node,
        Constraints {
            max_width: 480.0,
            max_height: 320.0,
        },
    );
    let dl = app.last_display_list.clone();
    clear_canvas_painters();
    dl
}

#[test]
fn shader_uniforms_builder_serializes_to_custom_shader_and_metadata() {
    let u = ShaderUniforms::new(42)
        .with_time(3.25)
        .with_resolution(320.0, 180.0)
        .with_pointer(0.25, 0.75)
        .with_intensity(1.4)
        .with_accent([0.2, 0.6, 1.0, 0.8])
        .with_sample_radius(18.0)
        .with_param(0, 7.5)
        .with_param(3, -2.0);

    match u.to_custom_shader() {
        BackdropMaterial::CustomShader {
            shader_id,
            tint,
            sample_radius,
            params,
        } => {
            assert_eq!(shader_id, 42);
            assert!((tint.b - 1.0).abs() < 1e-5);
            assert!((sample_radius - 18.0).abs() < 1e-5);
            assert_eq!(params, [3.25, 0.25, 0.75, 1.4]);
        }
        other => panic!("expected CustomShader, got {other:?}"),
    }

    match u.to_custom_shader_with_custom_params() {
        BackdropMaterial::CustomShader { params, .. } => {
            assert_eq!(params, [7.5, 0.0, 0.0, -2.0]);
        }
        other => panic!("expected CustomShader, got {other:?}"),
    }

    let meta = u.to_metadata_array();
    assert_eq!(meta[0], 3.25);
    assert_eq!(meta[1], 320.0);
    assert_eq!(meta[2], 180.0);
    assert_eq!(meta[10], 7.5);
    assert_eq!(meta[13], -2.0);
}

#[test]
fn specular_sheen_card_tracks_pointer_and_emits_fresnel_strip() {
    let dl_left = mount(|| {
        specular_sheen_card(
            "sheen_left",
            240.0,
            140.0,
            [0.15, 0.25],
            [0.3, 0.7, 1.0, 0.9],
            container(txt!("Card")).pad(12.0),
        )
    });
    let dl_right = mount(|| {
        specular_sheen_card(
            "sheen_right",
            240.0,
            140.0,
            [0.85, 0.75],
            [0.3, 0.7, 1.0, 0.9],
            container(txt!("Card")).pad(12.0),
        )
    });

    let center_of = |dl: &DisplayList| {
        dl.commands.iter().find_map(|c| match c {
            DrawCommand::RadialGradient { center, .. } => Some(*center),
            _ => None,
        })
    };
    let (lx, ly) = center_of(&dl_left).expect("left specular radial gradient");
    let (rx, ry) = center_of(&dl_right).expect("right specular radial gradient");
    assert!(rx > lx + 100.0);
    assert!(ry > ly + 50.0);

    assert!(dl_left.commands.iter().any(|c| matches!(
        c,
        DrawCommand::BackdropSurface {
            material: BackdropMaterial::CustomShader { shader_id, .. },
            ..
        } if *shader_id == SHADER_SPECULAR_SHEEN
    )));
    assert!(dl_left
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::LinearGradient { .. })));
    assert!(dl_left
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::Hairline { .. })));
}

#[test]
fn reflective_floor_shadow_emits_custom_shader_and_reflection_gradient() {
    let dl = mount(|| {
        reflective_floor_shadow("floor_ref", 260.0, 48.0, [0.4, 0.75, 1.0, 1.0], 0.35)
    });

    assert!(dl.commands.iter().any(|c| matches!(
        c,
        DrawCommand::BackdropSurface {
            material: BackdropMaterial::CustomShader { shader_id, .. },
            ..
        } if *shader_id == SHADER_REFLECTIVE_FLOOR
    )));
    assert!(dl.commands.iter().any(|c| matches!(
        c,
        DrawCommand::LinearGradient {
            start_color,
            end_color,
            ..
        } if (start_color.a - 0.35).abs() < 1e-4 && end_color.a == 0.0
    )));
    assert!(dl
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::RadialGradient { .. })));
}

#[test]
fn ambient_mesh_shader_animates_three_orbs_over_time() {
    let palette = [
        [0.2, 0.5, 1.0, 0.45],
        [0.85, 0.3, 0.9, 0.4],
        [0.15, 0.85, 0.7, 0.35],
    ];
    let dl_t0 = mount(|| ambient_mesh_shader("mesh_t0", 300.0, 180.0, 0.0, palette));
    let dl_t1 = mount(|| ambient_mesh_shader("mesh_t1", 300.0, 180.0, 1.5, palette));

    let centers = |dl: &DisplayList| -> Vec<(f32, f32)> {
        dl.commands
            .iter()
            .filter_map(|c| match c {
                DrawCommand::RadialGradient { center, .. } => Some(*center),
                _ => None,
            })
            .collect()
    };

    let c0 = centers(&dl_t0);
    let c1 = centers(&dl_t1);
    assert_eq!(c0.len(), 3);
    assert_eq!(c1.len(), 3);
    assert_ne!(c0, c1, "mesh orb centers must animate with elapsed_secs");
    assert!(dl_t0.commands.iter().any(|c| matches!(
        c,
        DrawCommand::BackdropSurface {
            material: BackdropMaterial::CustomShader { shader_id, .. },
            ..
        } if *shader_id == SHADER_AMBIENT_MESH
    )));
}
