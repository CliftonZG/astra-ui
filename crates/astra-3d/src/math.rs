//! Lightweight 3D linear algebra primitives (`Vec3`, `Vec4`, `Mat4`).
//!
//! Matrices are stored in column-major order (`cols[col][row]`) and use a
//! right-handed coordinate system where cameras look down `-Z`.

use std::ops::{Add, Div, Mul, Neg, Sub};

use astra_render::Rect;

const EPSILON: f32 = 1e-7;

/// Three-component 3D vector or point.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);
    pub const ONE: Self = Self::new(1.0, 1.0, 1.0);
    pub const X: Self = Self::new(1.0, 0.0, 0.0);
    pub const Y: Self = Self::new(0.0, 1.0, 0.0);
    pub const Z: Self = Self::new(0.0, 0.0, 1.0);

    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[must_use]
    pub const fn splat(v: f32) -> Self {
        Self { x: v, y: v, z: v }
    }

    #[must_use]
    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    #[must_use]
    pub fn cross(self, rhs: Self) -> Self {
        Self {
            x: self.y * rhs.z - self.z * rhs.y,
            y: self.z * rhs.x - self.x * rhs.z,
            z: self.x * rhs.y - self.y * rhs.x,
        }
    }

    #[must_use]
    pub fn length_squared(self) -> f32 {
        self.dot(self)
    }

    #[must_use]
    pub fn length(self) -> f32 {
        self.length_squared().sqrt()
    }

    /// Returns a unit-length vector in the same direction, or [`Vec3::ZERO`] if near-zero.
    #[must_use]
    pub fn normalize(self) -> Self {
        let len = self.length();
        if len > EPSILON {
            self / len
        } else {
            Self::ZERO
        }
    }

    #[must_use]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        self + (other - self) * t
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;

    fn mul(self, rhs: f32) -> Self::Output {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl Mul<Vec3> for f32 {
    type Output = Vec3;

    fn mul(self, rhs: Vec3) -> Self::Output {
        rhs * self
    }
}

impl Div<f32> for Vec3 {
    type Output = Self;

    fn div(self, rhs: f32) -> Self::Output {
        Self::new(self.x / rhs, self.y / rhs, self.z / rhs)
    }
}

impl Neg for Vec3 {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// Four-component homogeneous vector.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Vec4 {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0, 0.0);

    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }

    #[must_use]
    pub const fn from_point(p: Vec3) -> Self {
        Self::new(p.x, p.y, p.z, 1.0)
    }

    #[must_use]
    pub const fn from_dir(d: Vec3) -> Self {
        Self::new(d.x, d.y, d.z, 0.0)
    }

    #[must_use]
    pub const fn truncate(self) -> Vec3 {
        Vec3::new(self.x, self.y, self.z)
    }

    #[must_use]
    pub fn dot(self, rhs: Self) -> f32 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z + self.w * rhs.w
    }
}

/// Column-major 4×4 transformation and projection matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4 {
    pub cols: [[f32; 4]; 4],
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat4 {
    pub const IDENTITY: Self = Self {
        cols: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    #[must_use]
    pub const fn from_cols(cols: [[f32; 4]; 4]) -> Self {
        Self { cols }
    }

    /// Multiplies `self` by column vector `v`.
    #[must_use]
    pub fn mul_vec4(self, v: Vec4) -> Vec4 {
        let c = &self.cols;
        Vec4::new(
            c[0][0] * v.x + c[1][0] * v.y + c[2][0] * v.z + c[3][0] * v.w,
            c[0][1] * v.x + c[1][1] * v.y + c[2][1] * v.z + c[3][1] * v.w,
            c[0][2] * v.x + c[1][2] * v.y + c[2][2] * v.z + c[3][2] * v.w,
            c[0][3] * v.x + c[1][3] * v.y + c[2][3] * v.z + c[3][3] * v.w,
        )
    }

    /// Multiplies `self * rhs` (applies `rhs` first, then `self`).
    #[must_use]
    pub fn mul_mat4(self, rhs: Self) -> Self {
        let mut out = [[0.0_f32; 4]; 4];
        for (col_idx, rhs_col) in rhs.cols.iter().enumerate() {
            let v = self.mul_vec4(Vec4::new(rhs_col[0], rhs_col[1], rhs_col[2], rhs_col[3]));
            out[col_idx] = [v.x, v.y, v.z, v.w];
        }
        Self { cols: out }
    }

    #[must_use]
    pub fn translation(t: Vec3) -> Self {
        Self {
            cols: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [t.x, t.y, t.z, 1.0],
            ],
        }
    }

    #[must_use]
    pub fn scale(s: Vec3) -> Self {
        Self {
            cols: [
                [s.x, 0.0, 0.0, 0.0],
                [0.0, s.y, 0.0, 0.0],
                [0.0, 0.0, s.z, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    #[must_use]
    pub fn rotation_x(radians: f32) -> Self {
        let (s, c) = radians.sin_cos();
        Self {
            cols: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, c, s, 0.0],
                [0.0, -s, c, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    #[must_use]
    pub fn rotation_y(radians: f32) -> Self {
        let (s, c) = radians.sin_cos();
        Self {
            cols: [
                [c, 0.0, -s, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [s, 0.0, c, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    #[must_use]
    pub fn rotation_z(radians: f32) -> Self {
        let (s, c) = radians.sin_cos();
        Self {
            cols: [
                [c, s, 0.0, 0.0],
                [-s, c, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    /// Right-handed perspective projection mapping view depth `[-near, -far]` to NDC `[-1, 1]`.
    #[must_use]
    pub fn perspective(fov_y_radians: f32, aspect: f32, near: f32, far: f32) -> Self {
        let safe_fov = fov_y_radians.clamp(0.01, std::f32::consts::PI - 0.01);
        let safe_aspect = if aspect.is_finite() && aspect > EPSILON {
            aspect
        } else {
            1.0
        };
        let safe_near = near.max(1e-4);
        let safe_far = far.max(safe_near + 1e-3);

        let f = 1.0 / (safe_fov * 0.5).tan();
        let inv_range = 1.0 / (safe_near - safe_far);

        Self {
            cols: [
                [f / safe_aspect, 0.0, 0.0, 0.0],
                [0.0, f, 0.0, 0.0],
                [0.0, 0.0, (safe_far + safe_near) * inv_range, -1.0],
                [0.0, 0.0, (2.0 * safe_far * safe_near) * inv_range, 0.0],
            ],
        }
    }

    /// Right-handed view matrix looking from `eye` toward `target` with hint `up`.
    #[must_use]
    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Self {
        let forward = (target - eye).normalize();
        if forward.length_squared() <= EPSILON {
            return Self::translation(-eye);
        }
        let mut right = forward.cross(up).normalize();
        if right.length_squared() <= EPSILON {
            let fallback_up = if forward.y.abs() < 0.9 {
                Vec3::Y
            } else {
                Vec3::X
            };
            right = forward.cross(fallback_up).normalize();
        }
        let true_up = right.cross(forward);

        Self {
            cols: [
                [right.x, true_up.x, -forward.x, 0.0],
                [right.y, true_up.y, -forward.y, 0.0],
                [right.z, true_up.z, -forward.z, 0.0],
                [
                    -right.dot(eye),
                    -true_up.dot(eye),
                    forward.dot(eye),
                    1.0,
                ],
            ],
        }
    }

    /// Projects a 3D point through `self` (typically `projection * view * model`) into `rect`.
    ///
    /// Returns `Some(Vec3 { x, y, z })` where `(x, y)` are logical screen coordinates inside `rect`
    /// and `z` is NDC depth in `[-1.0, 1.0]` (smaller is closer). Returns `None` if behind the
    /// camera or outside the near/far clip planes.
    #[must_use]
    pub fn project_to_rect(self, point: Vec3, rect: Rect) -> Option<Vec3> {
        let clip = self.mul_vec4(Vec4::from_point(point));
        if !clip.w.is_finite() || clip.w <= 1e-5 {
            return None;
        }
        let inv_w = 1.0 / clip.w;
        let ndc_x = clip.x * inv_w;
        let ndc_y = clip.y * inv_w;
        let ndc_z = clip.z * inv_w;
        if !ndc_x.is_finite() || !ndc_y.is_finite() || !ndc_z.is_finite() {
            return None;
        }
        if !(-1.0..=1.0).contains(&ndc_z) {
            return None;
        }

        let screen_x = rect.x + (ndc_x * 0.5 + 0.5) * rect.width;
        let screen_y = rect.y + (0.5 - ndc_y * 0.5) * rect.height;
        Some(Vec3::new(screen_x, screen_y, ndc_z))
    }
}

impl Mul for Mat4 {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self::Output {
        self.mul_mat4(rhs)
    }
}

impl Mul<Vec4> for Mat4 {
    type Output = Vec4;

    fn mul(self, rhs: Vec4) -> Self::Output {
        self.mul_vec4(rhs)
    }
}
