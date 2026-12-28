//! Indexed triangle meshes and built-in procedural 3D geometry generators.
//!
//! All built-in generators emit outward-facing counter-clockwise (CCW) triangles
//! with unit-length outward normals.

use std::f32::consts::{PI, TAU};

use astra_render::ColorRgba;

use crate::math::Vec3;

/// A single 3D mesh vertex with position, surface normal, and base RGBA color.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex3D {
    pub pos: Vec3,
    pub normal: Vec3,
    pub color: ColorRgba,
}

impl Vertex3D {
    #[must_use]
    pub const fn new(pos: Vec3, normal: Vec3, color: ColorRgba) -> Self {
        Self { pos, normal, color }
    }
}

/// Indexed triangle mesh.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mesh3D {
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<u32>,
}

impl Mesh3D {
    #[must_use]
    pub fn new(vertices: Vec<Vertex3D>, indices: Vec<u32>) -> Self {
        Self { vertices, indices }
    }

    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Returns `true` when `indices` contains complete triangles and every index is in bounds.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        if !self.indices.len().is_multiple_of(3) {
            return false;
        }
        let len = self.vertices.len();
        self.indices.iter().all(|&i| (i as usize) < len)
    }

    /// Generates an axis-aligned cube centered at the origin with edge length `size`.
    #[must_use]
    pub fn cube(size: f32, color: ColorRgba) -> Self {
        let h = size.abs() * 0.5;
        let faces: [([Vec3; 4], Vec3); 6] = [
            // +Z (front)
            (
                [
                    Vec3::new(-h, -h, h),
                    Vec3::new(h, -h, h),
                    Vec3::new(h, h, h),
                    Vec3::new(-h, h, h),
                ],
                Vec3::Z,
            ),
            // -Z (back)
            (
                [
                    Vec3::new(h, -h, -h),
                    Vec3::new(-h, -h, -h),
                    Vec3::new(-h, h, -h),
                    Vec3::new(h, h, -h),
                ],
                -Vec3::Z,
            ),
            // +X (right)
            (
                [
                    Vec3::new(h, -h, h),
                    Vec3::new(h, -h, -h),
                    Vec3::new(h, h, -h),
                    Vec3::new(h, h, h),
                ],
                Vec3::X,
            ),
            // -X (left)
            (
                [
                    Vec3::new(-h, -h, -h),
                    Vec3::new(-h, -h, h),
                    Vec3::new(-h, h, h),
                    Vec3::new(-h, h, -h),
                ],
                -Vec3::X,
            ),
            // +Y (top)
            (
                [
                    Vec3::new(-h, h, h),
                    Vec3::new(h, h, h),
                    Vec3::new(h, h, -h),
                    Vec3::new(-h, h, -h),
                ],
                Vec3::Y,
            ),
            // -Y (bottom)
            (
                [
                    Vec3::new(-h, -h, -h),
                    Vec3::new(h, -h, -h),
                    Vec3::new(h, -h, h),
                    Vec3::new(-h, -h, h),
                ],
                -Vec3::Y,
            ),
        ];

        let mut vertices = Vec::with_capacity(24);
        let mut indices = Vec::with_capacity(36);
        for (corners, normal) in faces {
            let base = vertices.len() as u32;
            for pos in corners {
                vertices.push(Vertex3D::new(pos, normal, color));
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        Self { vertices, indices }
    }

    /// Generates a UV sphere centered at the origin with `stacks >= 2` and `slices >= 3`.
    #[must_use]
    pub fn sphere(radius: f32, stacks: u32, slices: u32, color: ColorRgba) -> Self {
        let r = radius.abs();
        let stacks = stacks.max(2);
        let slices = slices.max(3);
        let stride = slices + 1;

        let mut vertices = Vec::with_capacity(((stacks + 1) * stride) as usize);
        for stack in 0..=stacks {
            let phi = PI * (stack as f32) / (stacks as f32);
            let (sin_phi, cos_phi) = phi.sin_cos();
            for slice in 0..=slices {
                let theta = TAU * (slice as f32) / (slices as f32);
                let (sin_theta, cos_theta) = theta.sin_cos();
                let normal = Vec3::new(sin_phi * cos_theta, cos_phi, sin_phi * sin_theta);
                vertices.push(Vertex3D::new(normal * r, normal, color));
            }
        }

        let mut indices = Vec::with_capacity((stacks * slices * 6) as usize);
        for stack in 0..stacks {
            for slice in 0..slices {
                let i0 = stack * stride + slice;
                let i1 = (stack + 1) * stride + slice;
                let i2 = i1 + 1;
                let i3 = i0 + 1;
                // Outward CCW winding when viewed from outside the sphere.
                if stack > 0 {
                    indices.extend_from_slice(&[i0, i3, i2]);
                }
                if stack + 1 < stacks {
                    indices.extend_from_slice(&[i0, i2, i1]);
                }
            }
        }
        Self { vertices, indices }
    }

    /// Generates a subdivided horizontal plane grid on `Y = 0` facing `+Y`.
    #[must_use]
    pub fn plane_grid(
        width: f32,
        depth: f32,
        subdivisions_x: u32,
        subdivisions_z: u32,
        color: ColorRgba,
    ) -> Self {
        let sx = subdivisions_x.max(1);
        let sz = subdivisions_z.max(1);
        let half_w = width.abs() * 0.5;
        let half_d = depth.abs() * 0.5;
        let stride = sx + 1;

        let mut vertices = Vec::with_capacity(((sz + 1) * stride) as usize);
        for iz in 0..=sz {
            let tz = (iz as f32) / (sz as f32);
            let z = -half_d + tz * depth.abs();
            for ix in 0..=sx {
                let tx = (ix as f32) / (sx as f32);
                let x = -half_w + tx * width.abs();
                vertices.push(Vertex3D::new(Vec3::new(x, 0.0, z), Vec3::Y, color));
            }
        }

        let mut indices = Vec::with_capacity((sx * sz * 6) as usize);
        for iz in 0..sz {
            for ix in 0..sx {
                let top_left = iz * stride + ix;
                let top_right = top_left + 1;
                let bottom_left = (iz + 1) * stride + ix;
                let bottom_right = bottom_left + 1;
                // CCW when looking down from +Y toward -Y.
                indices.extend_from_slice(&[
                    top_left,
                    bottom_left,
                    bottom_right,
                    top_left,
                    bottom_right,
                    top_right,
                ]);
            }
        }
        Self { vertices, indices }
    }

    /// Generates a regular octahedron centered at the origin with circumradius `radius`.
    #[must_use]
    pub fn octahedron(radius: f32, color: ColorRgba) -> Self {
        let r = radius.abs();
        let top = Vec3::new(0.0, r, 0.0);
        let bottom = Vec3::new(0.0, -r, 0.0);
        let px = Vec3::new(r, 0.0, 0.0);
        let nx = Vec3::new(-r, 0.0, 0.0);
        let pz = Vec3::new(0.0, 0.0, r);
        let nz = Vec3::new(0.0, 0.0, -r);

        let faces = [
            // Upper hemisphere (CCW outward)
            [top, pz, px],
            [top, px, nz],
            [top, nz, nx],
            [top, nx, pz],
            // Lower hemisphere (CCW outward)
            [bottom, px, pz],
            [bottom, nz, px],
            [bottom, nx, nz],
            [bottom, pz, nx],
        ];

        let mut vertices = Vec::with_capacity(24);
        let mut indices = Vec::with_capacity(24);
        for [a, b, c] in faces {
            let normal = (b - a).cross(c - a).normalize();
            let base = vertices.len() as u32;
            vertices.push(Vertex3D::new(a, normal, color));
            vertices.push(Vertex3D::new(b, normal, color));
            vertices.push(Vertex3D::new(c, normal, color));
            indices.extend_from_slice(&[base, base + 1, base + 2]);
        }
        Self { vertices, indices }
    }
}
