//! Physically-inspired 3D materials, point/spot lights, procedural skybox environment
//! maps, and surface shading (`shade_surface`).
//!
//! All lighting math is pure safe Rust (`#![forbid(unsafe_code)]`) with zero heavy
//! external dependencies and clamps all output channels cleanly to `[0.0, 1.0]`.

use std::f32::consts::PI;

use astra_render::ColorRgba;

use crate::math::Vec3;
use crate::scene::DirectionalLight;

/// Physically-inspired surface material parameters for 3D shading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material3D {
    pub albedo: ColorRgba,
    pub metallic: f32,
    pub roughness: f32,
    pub reflectivity: f32,
    pub emissive: [f32; 3],
    pub fresnel_f0: f32,
}

impl Default for Material3D {
    fn default() -> Self {
        Self::matte(ColorRgba {
            r: 0.8,
            g: 0.8,
            b: 0.8,
            a: 1.0,
        })
    }
}

impl Material3D {
    /// Diffuse matte dielectric surface (chalk, clay, matte plastic).
    #[must_use]
    pub const fn matte(albedo: ColorRgba) -> Self {
        Self {
            albedo,
            metallic: 0.0,
            roughness: 0.9,
            reflectivity: 0.04,
            emissive: [0.0, 0.0, 0.0],
            fresnel_f0: 0.04,
        }
    }

    /// Smooth coated dielectric with crisp specular highlights (lacquer, ceramic).
    #[must_use]
    pub const fn glossy(albedo: ColorRgba) -> Self {
        Self {
            albedo,
            metallic: 0.05,
            roughness: 0.2,
            reflectivity: 0.35,
            emissive: [0.0, 0.0, 0.0],
            fresnel_f0: 0.06,
        }
    }

    /// Highly reflective polished metallic surface (chrome, brushed steel).
    #[must_use]
    pub const fn chrome(albedo: ColorRgba) -> Self {
        Self {
            albedo,
            metallic: 0.98,
            roughness: 0.08,
            reflectivity: 0.92,
            emissive: [0.0, 0.0, 0.0],
            fresnel_f0: 0.85,
        }
    }

    /// Translucent tinted glass with strong Fresnel grazing reflections.
    #[must_use]
    pub const fn glass_tint(albedo: ColorRgba) -> Self {
        Self {
            albedo,
            metallic: 0.0,
            roughness: 0.06,
            reflectivity: 0.65,
            emissive: [0.0, 0.0, 0.0],
            fresnel_f0: 0.08,
        }
    }
}

/// Omnidirectional point light with smooth finite-radius distance attenuation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointLight {
    pub position: Vec3,
    pub color: ColorRgba,
    pub intensity: f32,
    pub radius: f32,
}

impl PointLight {
    #[must_use]
    pub const fn new(position: Vec3, color: ColorRgba, intensity: f32, radius: f32) -> Self {
        Self {
            position,
            color,
            intensity,
            radius,
        }
    }

    /// Smooth distance attenuation in `[0.0, 1.0]`, reaching `0.0` at `distance >= radius`.
    #[must_use]
    pub fn attenuation(&self, distance: f32) -> f32 {
        distance_attenuation(distance, self.radius)
    }
}

/// Focused cone spotlight with smooth inner/outer angular falloff and distance attenuation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpotLight {
    pub position: Vec3,
    pub direction: Vec3,
    pub inner_cone_radians: f32,
    pub outer_cone_radians: f32,
    pub color: ColorRgba,
    pub intensity: f32,
    pub radius: f32,
}

impl SpotLight {
    #[must_use]
    pub fn new(
        position: Vec3,
        direction: Vec3,
        inner_cone_radians: f32,
        outer_cone_radians: f32,
        color: ColorRgba,
        intensity: f32,
        radius: f32,
    ) -> Self {
        Self {
            position,
            direction: direction.normalize(),
            inner_cone_radians,
            outer_cone_radians,
            color,
            intensity,
            radius,
        }
    }

    /// Smooth angular cone attenuation in `[0.0, 1.0]` for unit vector `light_to_surface`.
    #[must_use]
    pub fn cone_factor(&self, light_to_surface: Vec3) -> f32 {
        let spot_dir = self.direction.normalize();
        let dir = light_to_surface.normalize();
        let cos_theta = spot_dir.dot(dir);
        let inner = self.inner_cone_radians.min(self.outer_cone_radians).cos();
        let outer = self.inner_cone_radians.max(self.outer_cone_radians).cos();
        smoothstep(outer, inner, cos_theta)
    }

    /// Combined cone and distance attenuation for a world-space point.
    #[must_use]
    pub fn attenuation_at(&self, world_pos: Vec3) -> f32 {
        let offset = world_pos - self.position;
        let dist = offset.length();
        let dist_att = distance_attenuation(dist, self.radius);
        if dist_att <= 0.0 || dist <= 1e-6 {
            return dist_att;
        }
        dist_att * self.cone_factor(offset / dist)
    }
}

/// Procedural zenith/horizon/ground skybox gradient for environment reflections.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvironmentMap {
    pub zenith: ColorRgba,
    pub horizon: ColorRgba,
    pub ground: ColorRgba,
    pub intensity: f32,
}

impl Default for EnvironmentMap {
    fn default() -> Self {
        Self::studio()
    }
}

impl EnvironmentMap {
    /// Balanced studio reflection environment (cool zenith, bright horizon, dark ground).
    #[must_use]
    pub const fn studio() -> Self {
        Self {
            zenith: ColorRgba {
                r: 0.16,
                g: 0.28,
                b: 0.52,
                a: 1.0,
            },
            horizon: ColorRgba {
                r: 0.72,
                g: 0.78,
                b: 0.88,
                a: 1.0,
            },
            ground: ColorRgba {
                r: 0.08,
                g: 0.09,
                b: 0.12,
                a: 1.0,
            },
            intensity: 0.7,
        }
    }

    /// Samples the procedural skybox along reflection direction `dir` (`R = reflect(-V, N)`).
    #[must_use]
    pub fn sample(&self, dir: Vec3) -> ColorRgba {
        let d = dir.normalize();
        let base = if d.y >= 0.0 {
            let t = d.y.clamp(0.0, 1.0).powf(0.65);
            lerp_color(self.horizon, self.zenith, t)
        } else {
            let t = (-d.y).clamp(0.0, 1.0).powf(0.55);
            lerp_color(self.horizon, self.ground, t)
        };
        let scale = self.intensity.max(0.0);
        ColorRgba {
            r: (base.r * scale).clamp(0.0, 1.0),
            g: (base.g * scale).clamp(0.0, 1.0),
            b: (base.b * scale).clamp(0.0, 1.0),
            a: 1.0,
        }
    }
}

/// Borrowed lighting environment passed into [`shade_surface`].
#[derive(Debug, Clone, Copy)]
pub struct LightingEnv<'a> {
    pub ambient_color: ColorRgba,
    pub ambient_intensity: f32,
    pub directional: Option<&'a DirectionalLight>,
    pub point_lights: &'a [PointLight],
    pub spot_lights: &'a [SpotLight],
    pub environment: Option<&'a EnvironmentMap>,
}

/// Reflects `incident` across unit `normal` (`R = I - 2 * dot(I, N) * N`).
#[must_use]
pub fn reflect(incident: Vec3, normal: Vec3) -> Vec3 {
    incident - normal * (2.0 * incident.dot(normal))
}

/// Schlick Fresnel approximation for view-normal cosine `cos_theta` and base reflectance `f0`.
#[must_use]
pub fn schlick_fresnel(cos_theta: f32, f0: f32) -> f32 {
    let f0 = f0.clamp(0.0, 1.0);
    let one_minus = (1.0 - cos_theta.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    f0 + (1.0 - f0) * one_minus.powi(5)
}

/// Shades a 3D surface point with Blinn-Phong/Cook-Torrance-inspired diffuse + specular,
/// Schlick Fresnel rim, procedural environment reflection, and emissive emission.
///
/// Output channels are clamped cleanly to `[0.0, 1.0]`.
#[must_use]
pub fn shade_surface(
    world_pos: Vec3,
    world_normal: Vec3,
    view_pos: Vec3,
    material: &Material3D,
    lighting: &LightingEnv<'_>,
) -> ColorRgba {
    let n = world_normal.normalize();
    let v = (view_pos - world_pos).normalize();
    let ndotv = n.dot(v).max(0.0);

    let metallic = material.metallic.clamp(0.0, 1.0);
    let roughness = material.roughness.clamp(0.04, 1.0);
    let reflectivity = material.reflectivity.clamp(0.0, 1.0);
    let fresnel = schlick_fresnel(ndotv, material.fresnel_f0);
    let shininess = (2.0 / (roughness * roughness) - 2.0).clamp(2.0, 256.0);
    let diffuse_k = 1.0 - metallic;

    let amb = lighting.ambient_intensity.max(0.0) * (0.35 + 0.65 * diffuse_k);
    let mut rgb = [
        material.albedo.r * lighting.ambient_color.r * amb,
        material.albedo.g * lighting.ambient_color.g * amb,
        material.albedo.b * lighting.ambient_color.b * amb,
    ];

    let ctx = LightAccumCtx {
        n,
        v,
        material,
        metallic,
        shininess,
        diffuse_k,
    };

    if let Some(dir) = lighting.directional {
        let to_light = dir.to_light();
        accumulate_light(&ctx, to_light, dir.color, dir.intensity.max(0.0), &mut rgb);
    }

    for pt in lighting.point_lights {
        let to_pt = pt.position - world_pos;
        let dist = to_pt.length();
        let att = pt.attenuation(dist);
        if att > 0.0 && dist > 1e-6 {
            accumulate_light(&ctx, to_pt / dist, pt.color, pt.intensity.max(0.0) * att, &mut rgb);
        }
    }

    for spot in lighting.spot_lights {
        let to_spot = spot.position - world_pos;
        let dist = to_spot.length();
        let att = spot.attenuation_at(world_pos);
        if att > 0.0 && dist > 1e-6 {
            accumulate_light(
                &ctx,
                to_spot / dist,
                spot.color,
                spot.intensity.max(0.0) * att,
                &mut rgb,
            );
        }
    }

    apply_environment_and_fresnel(
        n,
        v,
        material,
        metallic,
        roughness,
        reflectivity,
        fresnel,
        lighting,
        &mut rgb,
    );

    ColorRgba {
        r: (rgb[0] + material.emissive[0].max(0.0)).clamp(0.0, 1.0),
        g: (rgb[1] + material.emissive[1].max(0.0)).clamp(0.0, 1.0),
        b: (rgb[2] + material.emissive[2].max(0.0)).clamp(0.0, 1.0),
        a: material.albedo.a.clamp(0.0, 1.0),
    }
}

struct LightAccumCtx<'a> {
    n: Vec3,
    v: Vec3,
    material: &'a Material3D,
    metallic: f32,
    shininess: f32,
    diffuse_k: f32,
}

fn accumulate_light(
    ctx: &LightAccumCtx<'_>,
    to_light: Vec3,
    light_color: ColorRgba,
    radiance: f32,
    rgb: &mut [f32; 3],
) {
    if radiance <= 0.0 {
        return;
    }
    let ndotl = ctx.n.dot(to_light).max(0.0);
    if ndotl <= 0.0 {
        return;
    }

    let half = (to_light + ctx.v).normalize();
    let ndoth = ctx.n.dot(half).max(0.0);
    let hdotv = half.dot(ctx.v).max(0.0);
    let fresnel_h = schlick_fresnel(hdotv, ctx.material.fresnel_f0);
    let spec_weight = fresnel_h.max(ctx.material.reflectivity.clamp(0.0, 1.0) * 0.45);
    let norm = ((ctx.shininess + 8.0) / (8.0 * PI)).min(6.0);
    let spec = ndoth.powf(ctx.shininess) * norm * ndotl * spec_weight;

    let alb = [
        ctx.material.albedo.r,
        ctx.material.albedo.g,
        ctx.material.albedo.b,
    ];
    let lcol = [light_color.r, light_color.g, light_color.b];

    for i in 0..3 {
        let diff_term = alb[i] * ctx.diffuse_k * ndotl;
        let spec_tint = lerp(1.0, alb[i], ctx.metallic);
        let spec_term = spec_tint * spec;
        rgb[i] += lcol[i] * radiance * (diff_term + spec_term);
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_environment_and_fresnel(
    n: Vec3,
    v: Vec3,
    material: &Material3D,
    metallic: f32,
    roughness: f32,
    reflectivity: f32,
    fresnel: f32,
    lighting: &LightingEnv<'_>,
    rgb: &mut [f32; 3],
) {
    let alb = [material.albedo.r, material.albedo.g, material.albedo.b];
    if let Some(env) = lighting.environment {
        let refl_dir = reflect(-v, n).normalize();
        let env_col = env.sample(refl_dir);
        let env_rgb = [env_col.r, env_col.g, env_col.b];
        let smooth_factor = 1.0 - roughness * 0.75;
        let weight = (reflectivity * smooth_factor + fresnel * 0.45 * reflectivity).clamp(0.0, 1.0);
        for i in 0..3 {
            let tint = lerp(1.0, alb[i], metallic);
            rgb[i] = lerp(rgb[i], env_rgb[i] * tint, weight * 0.65) + env_rgb[i] * tint * (weight * 0.35);
        }
    } else if reflectivity > 0.0 {
        let rim = fresnel * reflectivity * 0.35;
        let amb = [
            lighting.ambient_color.r,
            lighting.ambient_color.g,
            lighting.ambient_color.b,
        ];
        for i in 0..3 {
            rgb[i] += amb[i] * rim;
        }
    }
}

fn distance_attenuation(distance: f32, radius: f32) -> f32 {
    if !distance.is_finite() || distance < 0.0 {
        return 0.0;
    }
    if radius > 0.0 {
        if distance >= radius {
            return 0.0;
        }
        let ratio = (distance / radius).clamp(0.0, 1.0);
        let window = (1.0 - ratio * ratio).max(0.0);
        (window * window) / (1.0 + distance * distance * 0.25)
    } else {
        1.0 / (1.0 + distance * distance * 0.25)
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if span.abs() <= 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn lerp_color(a: ColorRgba, b: ColorRgba, t: f32) -> ColorRgba {
    ColorRgba {
        r: lerp(a.r, b.r, t),
        g: lerp(a.g, b.g, t),
        b: lerp(a.b, b.b, t),
        a: lerp(a.a, b.a, t),
    }
}

#[cfg(test)]
mod tests {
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
}
