use super::*;

const WHITE: ColorRgba = ColorRgba {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

#[test]
fn schlick_fresnel_peaks_at_grazing_angle_vs_normal_incidence() {
    let f_normal = schlick_fresnel(1.0, 0.04);
    let f_mid = schlick_fresnel(0.5, 0.04);
    let f_grazing = schlick_fresnel(0.0, 0.04);

    assert!((f_normal - 0.04).abs() < 1e-5);
    assert!(f_mid > f_normal);
    assert!((f_grazing - 1.0).abs() < 1e-5);
    assert!(f_grazing > f_mid);
}

#[test]
fn specular_highlight_peaks_at_mirror_reflection_angle() {
    let mat = Material3D::glossy(ColorRgba {
        r: 0.2,
        g: 0.2,
        b: 0.25,
        a: 1.0,
    });
    let pos = Vec3::ZERO;
    let normal = Vec3::Y;
    let view_pos = Vec3::new(0.0, 1.0, 1.0);

    // Light coming from (0, 1, -1) -> direction (0, -1, 1) has half-vector aligned with +Y.
    let peak_light = DirectionalLight {
        direction: Vec3::new(0.0, -1.0, 1.0).normalize(),
        color: WHITE,
        intensity: 1.0,
    };
    // Off-angle light with same elevation (same N·L) but shifted azimuth so H != N.
    let off_light = DirectionalLight {
        direction: Vec3::new(-1.0, -1.0, -1.0).normalize(),
        color: WHITE,
        intensity: 1.0,
    };

    let peak = shade_surface(
        pos,
        normal,
        view_pos,
        &mat,
        &LightingEnv {
            ambient_color: WHITE,
            ambient_intensity: 0.0,
            directional: Some(&peak_light),
            point_lights: &[],
            spot_lights: &[],
            environment: None,
        },
    );
    let off = shade_surface(
        pos,
        normal,
        view_pos,
        &mat,
        &LightingEnv {
            ambient_color: WHITE,
            ambient_intensity: 0.0,
            directional: Some(&off_light),
            point_lights: &[],
            spot_lights: &[],
            environment: None,
        },
    );

    assert!(
        peak.r > off.r + 0.15,
        "specular peak ({}) should be noticeably brighter than off-angle ({})",
        peak.r,
        off.r
    );
    assert!((0.0..=1.0).contains(&peak.r));
    assert!((0.0..=1.0).contains(&peak.g));
    assert!((0.0..=1.0).contains(&peak.b));
}

#[test]
fn point_light_attenuation_decays_monotonically_to_zero_at_radius() {
    let light = PointLight::new(Vec3::new(0.0, 2.0, 0.0), WHITE, 1.5, 10.0);
    let a0 = light.attenuation(0.0);
    let a2 = light.attenuation(2.0);
    let a5 = light.attenuation(5.0);
    let a10 = light.attenuation(10.0);
    let a15 = light.attenuation(15.0);

    assert!((a0 - 1.0).abs() < 1e-5);
    assert!(a0 > a2 && a2 > a5 && a5 > a10);
    assert_eq!(a10, 0.0);
    assert_eq!(a15, 0.0);
}

#[test]
fn environment_map_samples_zenith_horizon_and_ground_cleanly() {
    let env = EnvironmentMap {
        zenith: ColorRgba {
            r: 0.1,
            g: 0.2,
            b: 0.9,
            a: 1.0,
        },
        horizon: ColorRgba {
            r: 0.8,
            g: 0.8,
            b: 0.8,
            a: 1.0,
        },
        ground: ColorRgba {
            r: 0.2,
            g: 0.1,
            b: 0.05,
            a: 1.0,
        },
        intensity: 1.0,
    };

    let up = env.sample(Vec3::Y);
    let horiz = env.sample(Vec3::X);
    let down = env.sample(-Vec3::Y);

    assert!((up.b - 0.9).abs() < 1e-4);
    assert!((horiz.r - 0.8).abs() < 1e-4);
    assert!((down.r - 0.2).abs() < 1e-4 && (down.b - 0.05).abs() < 1e-4);

    // Reflection of downward view ray off horizontal mirror (+Y) points upward to zenith.
    let v = Vec3::new(0.0, 1.0, 0.0);
    let refl = reflect(-v, Vec3::Y);
    let sampled = env.sample(refl);
    assert!((sampled.b - up.b).abs() < 1e-4);
}

#[test]
fn spotlight_cone_and_material_presets_clamp_cleanly() {
    let spot = SpotLight::new(
        Vec3::new(0.0, 4.0, 0.0),
        Vec3::new(0.0, -1.0, 0.0),
        0.25,
        0.6,
        WHITE,
        2.0,
        12.0,
    );
    let center_att = spot.attenuation_at(Vec3::ZERO);
    let outside_att = spot.attenuation_at(Vec3::new(6.0, 0.0, 0.0));
    assert!(center_att > 0.0);
    assert_eq!(outside_att, 0.0);

    let chrome = Material3D::chrome(WHITE);
    let glass = Material3D::glass_tint(ColorRgba {
        r: 0.6,
        g: 0.85,
        b: 1.0,
        a: 0.5,
    });
    let env = EnvironmentMap::studio();
    let lighting = LightingEnv {
        ambient_color: WHITE,
        ambient_intensity: 0.3,
        directional: None,
        point_lights: &[],
        spot_lights: &[spot],
        environment: Some(&env),
    };
    let c_out = shade_surface(Vec3::ZERO, Vec3::Y, Vec3::new(0.0, 2.0, 4.0), &chrome, &lighting);
    let g_out = shade_surface(Vec3::ZERO, Vec3::Y, Vec3::new(0.0, 2.0, 4.0), &glass, &lighting);
    assert!((0.0..=1.0).contains(&c_out.r) && (0.0..=1.0).contains(&c_out.b));
    assert!((g_out.a - 0.5).abs() < 1e-5);
}
