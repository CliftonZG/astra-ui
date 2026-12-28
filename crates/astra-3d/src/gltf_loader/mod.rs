//! Zero-dependency GPU mesh conversion, Wavefront OBJ loader, and lightweight glTF 2.0 JSON parser.


mod gltf_json;
pub use gltf_json::*;


use astra_render::ColorRgba;

use crate::math::Vec3;
use crate::mesh::{Mesh3D, Vertex3D};

/// Interleaved GPU-ready 3D vertex layout (`pos`, `normal`, `uv`, `color`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuVertex3D {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

impl GpuVertex3D {
    /// Creates a GPU vertex from a [`Vertex3D`] and texture coordinates.
    #[must_use]
    pub const fn from_vertex3d(v: &Vertex3D, uv: [f32; 2]) -> Self {
        Self {
            pos: [v.pos.x, v.pos.y, v.pos.z],
            normal: [v.normal.x, v.normal.y, v.normal.z],
            uv,
            color: [v.color.r, v.color.g, v.color.b, v.color.a],
        }
    }
}

/// GPU-ready indexed triangle mesh with precomputed axis-aligned bounding box.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GpuMesh3D {
    pub vertices: Vec<GpuVertex3D>,
    pub indices: Vec<u32>,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
}

impl GpuMesh3D {
    /// Converts a CPU [`Mesh3D`] into a [`GpuMesh3D`] and computes its AABB bounds.
    #[must_use]
    pub fn from_mesh(mesh: &Mesh3D) -> Self {
        if mesh.vertices.is_empty() {
            return Self::default();
        }
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        let mut vertices = Vec::with_capacity(mesh.vertices.len());
        for v in &mesh.vertices {
            let p = [v.pos.x, v.pos.y, v.pos.z];
            for axis in 0..3 {
                min[axis] = min[axis].min(p[axis]);
                max[axis] = max[axis].max(p[axis]);
            }
            vertices.push(GpuVertex3D::from_vertex3d(v, [0.0, 0.0]));
        }
        Self {
            vertices,
            indices: mesh.indices.clone(),
            bounds_min: min,
            bounds_max: max,
        }
    }

    /// Number of triangles in this GPU mesh.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Center point of the mesh bounding box.
    #[must_use]
    pub fn center(&self) -> [f32; 3] {
        [
            0.5 * (self.bounds_min[0] + self.bounds_max[0]),
            0.5 * (self.bounds_min[1] + self.bounds_max[1]),
            0.5 * (self.bounds_min[2] + self.bounds_max[2]),
        ]
    }

    /// Full extents (`bounds_max - bounds_min`) of the mesh bounding box.
    #[must_use]
    pub fn extents(&self) -> [f32; 3] {
        [
            self.bounds_max[0] - self.bounds_min[0],
            self.bounds_max[1] - self.bounds_min[1],
            self.bounds_max[2] - self.bounds_min[2],
        ]
    }

    /// Returns `true` when `indices` contains complete triangles and all indices are in bounds.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        if !self.indices.len().is_multiple_of(3) {
            return false;
        }
        let len = self.vertices.len();
        self.indices.iter().all(|&i| (i as usize) < len)
    }
}

impl From<&Mesh3D> for GpuMesh3D {
    fn from(mesh: &Mesh3D) -> Self {
        Self::from_mesh(mesh)
    }
}

/// Parses a Wavefront `.obj` mesh into a [`Mesh3D`].
///
/// Supports `v` (with optional RGB vertex colors), `vn`, and `f` (`v`, `v/vt`, `v//vn`, `v/vt/vn`)
/// with both positive 1-based and negative relative indices. Polygons with more than 3 vertices
/// are fan-triangulated. Missing vertex normals are computed automatically from triangle faces.
pub fn parse_obj_mesh(obj_src: &str, default_color: ColorRgba) -> Result<Mesh3D, String> {
    let mut positions: Vec<(Vec3, ColorRgba)> = Vec::new();
    let mut normals: Vec<Vec3> = Vec::new();
    let mut vertices: Vec<Vertex3D> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for (line_idx, raw_line) in obj_src.lines().enumerate() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(tag) = parts.next() else {
            continue;
        };
        let line_no = line_idx + 1;
        match tag {
            "v" => positions.push(parse_obj_vertex(parts, default_color, line_no)?),
            "vn" => normals.push(parse_obj_vec3(parts, line_no, "vn")?.normalize()),
            "f" => parse_obj_face(
                parts,
                &positions,
                &normals,
                &mut vertices,
                &mut indices,
                line_no,
            )?,
            _ => {}
        }
    }

    if indices.is_empty() {
        return Err("OBJ source contains no faces".to_string());
    }
    Ok(Mesh3D::new(vertices, indices))
}

fn parse_obj_vec3<'a>(
    mut parts: impl Iterator<Item = &'a str>,
    line_no: usize,
    tag: &str,
) -> Result<Vec3, String> {
    let x = parse_f32_token(parts.next(), line_no, tag)?;
    let y = parse_f32_token(parts.next(), line_no, tag)?;
    let z = parse_f32_token(parts.next(), line_no, tag)?;
    Ok(Vec3::new(x, y, z))
}

fn parse_obj_vertex<'a>(
    mut parts: impl Iterator<Item = &'a str>,
    default_color: ColorRgba,
    line_no: usize,
) -> Result<(Vec3, ColorRgba), String> {
    let x = parse_f32_token(parts.next(), line_no, "v")?;
    let y = parse_f32_token(parts.next(), line_no, "v")?;
    let z = parse_f32_token(parts.next(), line_no, "v")?;
    let color = match (parts.next(), parts.next(), parts.next()) {
        (Some(rs), Some(gs), Some(bs)) => ColorRgba {
            r: parse_f32_token(Some(rs), line_no, "v color")?.clamp(0.0, 1.0),
            g: parse_f32_token(Some(gs), line_no, "v color")?.clamp(0.0, 1.0),
            b: parse_f32_token(Some(bs), line_no, "v color")?.clamp(0.0, 1.0),
            a: default_color.a,
        },
        _ => default_color,
    };
    Ok((Vec3::new(x, y, z), color))
}

fn parse_f32_token(token: Option<&str>, line_no: usize, ctx: &str) -> Result<f32, String> {
    let raw = token.ok_or_else(|| format!("OBJ line {line_no}: missing float in `{ctx}`"))?;
    raw.parse::<f32>()
        .map_err(|_| format!("OBJ line {line_no}: invalid float `{raw}` in `{ctx}`"))
}

fn resolve_obj_index(raw: &str, len: usize, line_no: usize, kind: &str) -> Result<usize, String> {
    let idx = raw
        .parse::<isize>()
        .map_err(|_| format!("OBJ line {line_no}: invalid {kind} index `{raw}`"))?;
    let resolved = if idx > 0 {
        idx - 1
    } else if idx < 0 {
        (len as isize) + idx
    } else {
        return Err(format!("OBJ line {line_no}: {kind} index 0 is invalid"));
    };
    if resolved < 0 || (resolved as usize) >= len {
        return Err(format!(
            "OBJ line {line_no}: {kind} index `{idx}` out of bounds (len {len})"
        ));
    }
    Ok(resolved as usize)
}

fn parse_obj_face<'a>(
    parts: impl Iterator<Item = &'a str>,
    positions: &[(Vec3, ColorRgba)],
    normals: &[Vec3],
    vertices: &mut Vec<Vertex3D>,
    indices: &mut Vec<u32>,
    line_no: usize,
) -> Result<(), String> {
    let mut face_verts: Vec<(Vec3, Option<Vec3>, ColorRgba)> = Vec::new();
    for token in parts {
        let mut comps = token.split('/');
        let v_str = comps.next().unwrap_or("");
        let _vt_str = comps.next();
        let vn_str = comps.next();

        let vi = resolve_obj_index(v_str, positions.len(), line_no, "vertex")?;
        let (pos, color) = positions[vi];
        let normal = match vn_str {
            Some(s) if !s.is_empty() => {
                let ni = resolve_obj_index(s, normals.len(), line_no, "normal")?;
                Some(normals[ni])
            }
            _ => None,
        };
        face_verts.push((pos, normal, color));
    }

    if face_verts.len() < 3 {
        return Err(format!(
            "OBJ line {line_no}: face requires at least 3 vertices, got {}",
            face_verts.len()
        ));
    }

    for i in 1..(face_verts.len() - 1) {
        let tri = [face_verts[0], face_verts[i], face_verts[i + 1]];
        let face_normal = compute_triangle_normal(tri[0].0, tri[1].0, tri[2].0);
        let base = vertices.len() as u32;
        for (pos, opt_normal, color) in tri {
            vertices.push(Vertex3D::new(pos, opt_normal.unwrap_or(face_normal), color));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    Ok(())
}

fn compute_triangle_normal(a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let cross = (b - a).cross(c - a);
    if cross.length_squared() <= 1e-12 {
        Vec3::Y
    } else {
        cross.normalize()
    }
}

/// Summary of a mesh entry extracted from a glTF 2.0 JSON document.
#[cfg(test)]
mod tests;
