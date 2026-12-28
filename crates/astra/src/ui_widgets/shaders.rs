//! Opt-in 2D/UI shader, lighting, and reflection effects.
//!
//! Built on [`astra_render::effects::BackdropMaterial::CustomShader`], `canvas_view`,
//! and `zstack`, so every effect works identically across `wgpu`, Metal, and software
//! renderers with zero unsafe code.

use crate::prelude::*;
use astra_render::effects::{BackdropMaterial, EffectPolicy};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};

/// Reserved custom shader ID for cursor-tracking specular sheen cards.
pub const SHADER_SPECULAR_SHEEN: u64 = 0xA57A_0001;
/// Reserved custom shader ID for glossy floor reflection shadows.
pub const SHADER_REFLECTIVE_FLOOR: u64 = 0xA57A_0002;
/// Reserved custom shader ID for animated organic multi-orb mesh gradients.
pub const SHADER_AMBIENT_MESH: u64 = 0xA57A_0003;

fn rgba(c: [f32; 4]) -> ColorRgba {
    ColorRgba {
        r: c[0].clamp(0.0, 1.0),
        g: c[1].clamp(0.0, 1.0),
        b: c[2].clamp(0.0, 1.0),
        a: c[3].clamp(0.0, 1.0),
    }
}

fn sanitize_f32(v: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

/// Typed uniform builder for [`BackdropMaterial::CustomShader`] and shader effect metadata.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShaderUniforms {
    pub shader_id: u64,
    pub time: f32,
    pub resolution: [f32; 2],
    pub pointer: [f32; 2],
    pub intensity: f32,
    pub accent: [f32; 4],
    pub sample_radius: f32,
    pub custom: [f32; 4],
}

impl ShaderUniforms {
    #[must_use]
    pub const fn new(shader_id: u64) -> Self {
        Self {
            shader_id,
            time: 0.0,
            resolution: [1.0, 1.0],
            pointer: [0.5, 0.5],
            intensity: 1.0,
            accent: [1.0, 1.0, 1.0, 1.0],
            sample_radius: 12.0,
            custom: [0.0, 0.0, 0.0, 0.0],
        }
    }

    #[must_use]
    pub fn with_time(mut self, time: f32) -> Self {
        self.time = sanitize_f32(time, 0.0);
        self
    }

    #[must_use]
    pub fn with_resolution(mut self, width: f32, height: f32) -> Self {
        self.resolution = [
            sanitize_f32(width, 1.0).max(1.0),
            sanitize_f32(height, 1.0).max(1.0),
        ];
        self
    }

    #[must_use]
    pub fn with_pointer(mut self, u: f32, v: f32) -> Self {
        self.pointer = [
            sanitize_f32(u, 0.5).clamp(0.0, 1.0),
            sanitize_f32(v, 0.5).clamp(0.0, 1.0),
        ];
        self
    }

    #[must_use]
    pub fn with_intensity(mut self, intensity: f32) -> Self {
        self.intensity = sanitize_f32(intensity, 1.0).clamp(0.0, 4.0);
        self
    }

    #[must_use]
    pub fn with_accent(mut self, accent: [f32; 4]) -> Self {
        self.accent = [
            sanitize_f32(accent[0], 1.0).clamp(0.0, 1.0),
            sanitize_f32(accent[1], 1.0).clamp(0.0, 1.0),
            sanitize_f32(accent[2], 1.0).clamp(0.0, 1.0),
            sanitize_f32(accent[3], 1.0).clamp(0.0, 1.0),
        ];
        self
    }

    #[must_use]
    pub fn with_sample_radius(mut self, radius: f32) -> Self {
        self.sample_radius = sanitize_f32(radius, 0.0).max(0.0);
        self
    }

    /// Sets one of the four custom `f32` shader parameters (`index` in `0..4`).
    #[must_use]
    pub fn with_param(mut self, index: usize, value: f32) -> Self {
        if index < 4 {
            self.custom[index] = sanitize_f32(value, 0.0);
        }
        self
    }

    /// Sets all four custom `f32` shader parameters at once.
    #[must_use]
    pub fn with_params(mut self, params: [f32; 4]) -> Self {
        self.custom = [
            sanitize_f32(params[0], 0.0),
            sanitize_f32(params[1], 0.0),
            sanitize_f32(params[2], 0.0),
            sanitize_f32(params[3], 0.0),
        ];
        self
    }

    /// Serializes core uniforms (`[time, pointer.u, pointer.v, intensity]`) into a
    /// [`BackdropMaterial::CustomShader`].
    #[must_use]
    pub fn to_custom_shader(&self) -> BackdropMaterial {
        BackdropMaterial::CustomShader {
            shader_id: self.shader_id,
            tint: rgba(self.accent),
            sample_radius: self.sample_radius,
            params: [self.time, self.pointer[0], self.pointer[1], self.intensity],
        }
    }

    /// Serializes the four custom `f32` parameters into a [`BackdropMaterial::CustomShader`].
    #[must_use]
    pub fn to_custom_shader_with_custom_params(&self) -> BackdropMaterial {
        BackdropMaterial::CustomShader {
            shader_id: self.shader_id,
            tint: rgba(self.accent),
            sample_radius: self.sample_radius,
            params: self.custom,
        }
    }

    /// Packs all uniform values into a deterministic flat `f32` metadata array.
    #[must_use]
    pub fn to_metadata_array(&self) -> [f32; 14] {
        [
            self.time,
            self.resolution[0],
            self.resolution[1],
            self.pointer[0],
            self.pointer[1],
            self.intensity,
            self.accent[0],
            self.accent[1],
            self.accent[2],
            self.accent[3],
            self.custom[0],
            self.custom[1],
            self.custom[2],
            self.custom[3],
        ]
    }
}

/// Cursor-tracking radial specular lighting + Fresnel top-edge reflection strip over a surface.
pub fn specular_sheen_card(
    id: impl Into<String>,
    width: f32,
    height: f32,
    pointer_uv: [f32; 2],
    accent: [f32; 4],
    child: impl View + 'static,
) -> impl View {
    let w = sanitize_f32(width, 1.0).max(1.0);
    let h = sanitize_f32(height, 1.0).max(1.0);
    let u = sanitize_f32(pointer_uv[0], 0.5).clamp(0.0, 1.0);
    let v = sanitize_f32(pointer_uv[1], 0.5).clamp(0.0, 1.0);
    let uniforms = ShaderUniforms::new(SHADER_SPECULAR_SHEEN)
        .with_resolution(w, h)
        .with_pointer(u, v)
        .with_intensity(0.85)
        .with_accent(accent)
        .with_sample_radius(14.0);
    let material = uniforms.to_custom_shader();
    let accent_col = rgba(accent);

    zstack()
        .push(canvas_view(id, w, h, move |rect: Rect, dl: &mut DisplayList| {
            let radius = 12.0_f32.min(rect.height * 0.5).min(rect.width * 0.5);
            dl.push(DrawCommand::BackdropSurface {
                rect,
                radius,
                material,
                policy: EffectPolicy::FollowGlobal,
            });

            let cx = rect.x + u * rect.width;
            let cy = rect.y + v * rect.height;
            let glow_radius = rect.width.max(rect.height) * 0.65;
            dl.push(DrawCommand::RadialGradient {
                rect,
                radius,
                center: (cx, cy),
                gradient_radius: glow_radius.max(16.0),
                inner_color: accent_col.scale_alpha(0.32),
                outer_color: ColorRgba {
                    a: 0.0,
                    ..accent_col
                },
            });

            // Fresnel top-edge reflection strip.
            let strip_h = (rect.height * 0.14).clamp(4.0, 22.0);
            dl.push(DrawCommand::LinearGradient {
                rect: Rect::new(rect.x, rect.y, rect.width, strip_h),
                radius: radius.min(strip_h * 0.5),
                angle_deg: 90.0,
                start_color: ColorRgba {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 0.22,
                },
                end_color: ColorRgba {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 0.0,
                },
            });
            dl.push(DrawCommand::Hairline {
                x0: rect.x + radius * 0.5,
                y0: rect.y + 0.5,
                x1: rect.x + rect.width - radius * 0.5,
                y1: rect.y + 0.5,
                color: ColorRgba {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 0.38,
                },
            });
            dl.push(DrawCommand::RoundedBorder {
                rect,
                radius,
                width: 1.0,
                color: accent_col.scale_alpha(0.35),
            });
        }))
        .push(child)
}

/// Subtle glossy floor reflection gradient beneath hero/3D cards.
pub fn reflective_floor_shadow(
    id: impl Into<String>,
    width: f32,
    height: f32,
    tint: [f32; 4],
    reflection_alpha: f32,
) -> impl View {
    let w = sanitize_f32(width, 1.0).max(1.0);
    let h = sanitize_f32(height, 1.0).max(1.0);
    let alpha = sanitize_f32(reflection_alpha, 0.25).clamp(0.0, 1.0);
    let tint_col = rgba(tint);
    let uniforms = ShaderUniforms::new(SHADER_REFLECTIVE_FLOOR)
        .with_resolution(w, h)
        .with_intensity(alpha)
        .with_accent([tint_col.r, tint_col.g, tint_col.b, alpha])
        .with_sample_radius(8.0);
    let material = uniforms.to_custom_shader();

    canvas_view(id, w, h, move |rect: Rect, dl: &mut DisplayList| {
        let radius = 8.0_f32.min(rect.height * 0.5).min(rect.width * 0.5);
        dl.push(DrawCommand::BackdropSurface {
            rect,
            radius,
            material,
            policy: EffectPolicy::FollowGlobal,
        });

        // Soft contact shadow directly under the floating surface.
        dl.push(DrawCommand::RadialGradient {
            rect,
            radius,
            center: (rect.x + rect.width * 0.5, rect.y + rect.height * 0.15),
            gradient_radius: (rect.width * 0.48).max(12.0),
            inner_color: ColorRgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: (alpha * 0.75).clamp(0.0, 0.75),
            },
            outer_color: ColorRgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            },
        });

        // Vertical glossy floor reflection fade.
        dl.push(DrawCommand::LinearGradient {
            rect,
            radius,
            angle_deg: 90.0,
            start_color: ColorRgba {
                a: alpha,
                ..tint_col
            },
            end_color: ColorRgba {
                a: 0.0,
                ..tint_col
            },
        });

        // Horizon specular sheen hairline.
        dl.push(DrawCommand::Hairline {
            x0: rect.x + rect.width * 0.12,
            y0: rect.y + 1.0,
            x1: rect.x + rect.width * 0.88,
            y1: rect.y + 1.0,
            color: ColorRgba {
                a: (alpha * 0.9).clamp(0.0, 1.0),
                ..tint_col
            },
        });
    })
}

/// Animated multi-orb organic mesh-gradient shader effect.
pub fn ambient_mesh_shader(
    id: impl Into<String>,
    width: f32,
    height: f32,
    elapsed_secs: f32,
    palette: [[f32; 4]; 3],
) -> impl View {
    let w = sanitize_f32(width, 1.0).max(1.0);
    let h = sanitize_f32(height, 1.0).max(1.0);
    let t = sanitize_f32(elapsed_secs, 0.0);
    let colors = [rgba(palette[0]), rgba(palette[1]), rgba(palette[2])];
    let uniforms = ShaderUniforms::new(SHADER_AMBIENT_MESH)
        .with_time(t)
        .with_resolution(w, h)
        .with_intensity(0.9)
        .with_accent(palette[0])
        .with_sample_radius(16.0);
    let material = uniforms.to_custom_shader();

    canvas_view(id, w, h, move |rect: Rect, dl: &mut DisplayList| {
        let radius = 12.0_f32.min(rect.height * 0.5).min(rect.width * 0.5);
        dl.push(DrawCommand::BackdropSurface {
            rect,
            radius,
            material,
            policy: EffectPolicy::FollowGlobal,
        });

        let orb_specs = [
            (0.28 + 0.18 * (t * 0.65).sin(), 0.32 + 0.16 * (t * 0.48).cos(), 0.58),
            (0.72 + 0.16 * (t * 0.52 + 2.1).cos(), 0.42 + 0.18 * (t * 0.71 + 1.0).sin(), 0.52),
            (0.50 + 0.20 * (t * 0.43 + 4.2).sin(), 0.70 + 0.14 * (t * 0.61 + 2.6).cos(), 0.62),
        ];

        let max_dim = rect.width.max(rect.height).max(16.0);
        for (idx, (u, v, rad_scale)) in orb_specs.iter().enumerate() {
            let col = colors[idx];
            dl.push(DrawCommand::RadialGradient {
                rect,
                radius,
                center: (rect.x + u * rect.width, rect.y + v * rect.height),
                gradient_radius: max_dim * rad_scale,
                inner_color: col,
                outer_color: ColorRgba { a: 0.0, ..col },
            });
        }
    })
}

#[cfg(test)]
mod tests {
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
}
