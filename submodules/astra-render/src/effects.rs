//! Tiered transparency and visual-effect material model with per-surface override freedom.
//!
//! Apps express surface *intent* ([`BackdropMaterial`]) with continuous parameters while
//! users and platforms control the budget ([`EffectQuality`]). Individual surfaces can
//! still opt out or force/cap their own tier via [`EffectPolicy`].

use crate::display_list::ColorRgba;
use serde::{Deserialize, Serialize};

/// Global rendering budget controlling how expensive backdrop effects degrade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
pub enum EffectQuality {
    /// Solid opaque theme fills — zero alpha overdraw, zero backdrop reads.
    Opaque,
    /// Single-pass alpha tint + crisp specular border — zero blur passes.
    Lightweight,
    /// Cached Dual Kawase frosted blur + vibrancy saturation.
    #[default]
    Balanced,
    /// Full Apple-style Liquid Glass: cached blur, SDF bevel refraction, RGB dispersion, specular rim.
    Ultra,
}

impl EffectQuality {
    /// Cycles through quality presets (`Ultra -> Balanced -> Lightweight -> Opaque -> Ultra`).
    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::Ultra => Self::Balanced,
            Self::Balanced => Self::Lightweight,
            Self::Lightweight => Self::Opaque,
            Self::Opaque => Self::Ultra,
        }
    }

    /// Short human-readable label for toolbars or developer HUDs.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Opaque => "Opaque",
            Self::Lightweight => "Light",
            Self::Balanced => "Frosted",
            Self::Ultra => "Liquid",
        }
    }
}

/// Per-surface override policy giving developers and power users full freedom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EffectPolicy {
    /// Respects the global [`EffectQuality`] (and OS Reduce Transparency / Low Power Mode).
    #[default]
    FollowGlobal,
    /// Forces a specific tier for this surface regardless of global preset.
    Force(EffectQuality),
    /// Allows downgrading below global preset, never upgrading above the cap.
    Cap(EffectQuality),
}

impl EffectPolicy {
    /// Computes the effective quality tier for a surface under `global`.
    #[must_use]
    pub fn effective_quality(self, global: EffectQuality) -> EffectQuality {
        match self {
            Self::FollowGlobal => global,
            Self::Force(q) => q,
            Self::Cap(cap) => global.min(cap),
        }
    }
}

/// Declarative surface material supporting both lightweight translucency and Liquid Glass.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum BackdropMaterial {
    /// Fully opaque color fill (acts as an occlusion boundary).
    Solid { color: ColorRgba },
    /// Lightweight translucent fill with zero backdrop texture sampling.
    Tinted { tint: ColorRgba, opacity: f32 },
    /// Frosted acrylic/mica glass sampling a cached Dual Kawase blur pyramid.
    Frosted {
        tint: ColorRgba,
        blur_radius: f32,
        saturation: f32,
        rim_light: f32,
    },
    /// Apple-style Liquid Glass with SDF edge-bevel refraction, dispersion, and Fresnel sheen.
    LiquidGlass {
        tint: ColorRgba,
        blur_radius: f32,
        refraction: f32,
        dispersion: f32,
        rim_light: f32,
        thickness: f32,
        saturation: f32,
    },
    /// Escape hatch for user-registered custom backdrop shaders.
    CustomShader {
        shader_id: u64,
        tint: ColorRgba,
        sample_radius: f32,
        params: [f32; 4],
    },
}

impl BackdropMaterial {
    /// Resolves `self` against `global` quality and per-surface `policy`, degrading gracefully.
    #[must_use]
    pub fn resolve_for(self, global: EffectQuality, policy: EffectPolicy) -> Self {
        let q = policy.effective_quality(global);
        match (self, q) {
            (Self::Solid { color }, _) => Self::Solid { color },
            (Self::Tinted { tint, opacity: _ }, EffectQuality::Opaque) => Self::Solid {
                color: ColorRgba {
                    r: tint.r,
                    g: tint.g,
                    b: tint.b,
                    a: 1.0,
                },
            },
            (t @ Self::Tinted { .. }, _) => t,
            (
                Self::Frosted { tint, .. },
                EffectQuality::Opaque,
            ) => Self::Solid {
                color: ColorRgba {
                    r: tint.r,
                    g: tint.g,
                    b: tint.b,
                    a: 1.0,
                },
            },
            (
                Self::Frosted { tint, .. },
                EffectQuality::Lightweight,
            ) => Self::Tinted {
                tint,
                opacity: tint.a.clamp(0.84, 0.96),
            },
            (f @ Self::Frosted { .. }, EffectQuality::Balanced | EffectQuality::Ultra) => f,
            (
                Self::LiquidGlass { tint, .. },
                EffectQuality::Opaque,
            ) => Self::Solid {
                color: ColorRgba {
                    r: tint.r,
                    g: tint.g,
                    b: tint.b,
                    a: 1.0,
                },
            },
            (
                Self::LiquidGlass { tint, .. },
                EffectQuality::Lightweight,
            ) => Self::Tinted {
                tint,
                opacity: tint.a.clamp(0.82, 0.95),
            },
            (
                Self::LiquidGlass {
                    tint,
                    blur_radius,
                    saturation,
                    rim_light,
                    ..
                },
                EffectQuality::Balanced,
            ) => Self::Frosted {
                tint,
                blur_radius,
                saturation,
                rim_light,
            },
            (lg @ Self::LiquidGlass { .. }, EffectQuality::Ultra) => lg,
            (
                Self::CustomShader { tint, .. },
                EffectQuality::Opaque,
            ) => Self::Solid {
                color: ColorRgba {
                    r: tint.r,
                    g: tint.g,
                    b: tint.b,
                    a: 1.0,
                },
            },
            (c @ Self::CustomShader { .. }, _) => c,
        }
    }

    /// Screen-space halo radius (in logical pixels) sampled from the backdrop texture.
    #[must_use]
    pub fn sample_radius(self) -> f32 {
        match self {
            Self::Solid { .. } | Self::Tinted { .. } => 0.0,
            Self::Frosted { blur_radius, .. } => blur_radius.max(0.0),
            Self::LiquidGlass {
                blur_radius,
                refraction,
                ..
            } => blur_radius.max(0.0) + refraction.abs(),
            Self::CustomShader { sample_radius, .. } => sample_radius.max(0.0),
        }
    }
}
