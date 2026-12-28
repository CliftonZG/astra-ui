//! Zero-dependency GPU mesh conversion, Wavefront OBJ loader, and lightweight glTF 2.0 JSON parser.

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GltfMeshInfo {
    pub name: String,
    pub primitive_count: usize,
}

/// Summary of a scene graph node extracted from a glTF 2.0 JSON document.
#[derive(Debug, Clone, PartialEq)]
pub struct GltfNodeInfo {
    pub name: String,
    pub mesh: Option<usize>,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

/// Summary of a PBR metallic-roughness material extracted from a glTF 2.0 JSON document.
#[derive(Debug, Clone, PartialEq)]
pub struct GltfMaterialInfo {
    pub name: String,
    pub base_color_factor: [f32; 4],
    pub metallic_factor: f32,
    pub roughness_factor: f32,
}

/// Lightweight scene metadata parsed from an embedded glTF 2.0 JSON document.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GltfSceneInfo {
    pub asset_version: Option<String>,
    pub meshes: Vec<GltfMeshInfo>,
    pub nodes: Vec<GltfNodeInfo>,
    pub materials: Vec<GltfMaterialInfo>,
}

/// Parses an embedded glTF 2.0 JSON string into [`GltfSceneInfo`] without external crates.
///
/// Extracts `asset.version`, mesh names & primitive counts, node names & TRS transforms,
/// and material PBR `baseColorFactor`, `metallicFactor`, and `roughnessFactor`.
pub fn parse_gltf_embedded_json(json_src: &str) -> Result<GltfSceneInfo, String> {
    let root = JsonParser::new(json_src).parse()?;
    let root_obj = root
        .as_object()
        .ok_or_else(|| "glTF root must be a JSON object".to_string())?;

    let asset_version = get_field(root_obj, "asset")
        .and_then(JsonValue::as_object)
        .and_then(|asset| get_field(asset, "version"))
        .and_then(JsonValue::as_str)
        .map(str::to_string);

    let meshes = extract_gltf_meshes(root_obj);
    let nodes = extract_gltf_nodes(root_obj);
    let materials = extract_gltf_materials(root_obj);

    Ok(GltfSceneInfo {
        asset_version,
        meshes,
        nodes,
        materials,
    })
}

fn extract_gltf_meshes(root: &[(String, JsonValue)]) -> Vec<GltfMeshInfo> {
    let Some(arr) = get_field(root, "meshes").and_then(JsonValue::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            let obj = item.as_object()?;
            let name = get_field(obj, "name")
                .and_then(JsonValue::as_str)
                .map_or_else(|| format!("mesh_{idx}"), str::to_string);
            let primitive_count = get_field(obj, "primitives")
                .and_then(JsonValue::as_array)
                .map_or(0, Vec::len);
            Some(GltfMeshInfo {
                name,
                primitive_count,
            })
        })
        .collect()
}

fn extract_gltf_nodes(root: &[(String, JsonValue)]) -> Vec<GltfNodeInfo> {
    let Some(arr) = get_field(root, "nodes").and_then(JsonValue::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            let obj = item.as_object()?;
            let name = get_field(obj, "name")
                .and_then(JsonValue::as_str)
                .map_or_else(|| format!("node_{idx}"), str::to_string);
            let mesh = get_field(obj, "mesh")
                .and_then(JsonValue::as_f64)
                .and_then(|v| (v >= 0.0).then_some(v as usize));
            let translation = read_f32_array::<3>(get_field(obj, "translation"))
                .unwrap_or([0.0, 0.0, 0.0]);
            let rotation = read_f32_array::<4>(get_field(obj, "rotation"))
                .unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let scale = read_f32_array::<3>(get_field(obj, "scale")).unwrap_or([1.0, 1.0, 1.0]);
            Some(GltfNodeInfo {
                name,
                mesh,
                translation,
                rotation,
                scale,
            })
        })
        .collect()
}

fn extract_gltf_materials(root: &[(String, JsonValue)]) -> Vec<GltfMaterialInfo> {
    let Some(arr) = get_field(root, "materials").and_then(JsonValue::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .enumerate()
        .filter_map(|(idx, item)| {
            let obj = item.as_object()?;
            let name = get_field(obj, "name")
                .and_then(JsonValue::as_str)
                .map_or_else(|| format!("material_{idx}"), str::to_string);
            let pbr = get_field(obj, "pbrMetallicRoughness").and_then(JsonValue::as_object);
            let base_color_factor = pbr
                .and_then(|p| read_f32_array::<4>(get_field(p, "baseColorFactor")))
                .unwrap_or([1.0, 1.0, 1.0, 1.0]);
            let metallic_factor = pbr
                .and_then(|p| get_field(p, "metallicFactor"))
                .and_then(JsonValue::as_f64)
                .map_or(1.0, |v| v as f32);
            let roughness_factor = pbr
                .and_then(|p| get_field(p, "roughnessFactor"))
                .and_then(JsonValue::as_f64)
                .map_or(1.0, |v| v as f32);
            Some(GltfMaterialInfo {
                name,
                base_color_factor,
                metallic_factor,
                roughness_factor,
            })
        })
        .collect()
}

fn get_field<'a>(obj: &'a [(String, JsonValue)], key: &str) -> Option<&'a JsonValue> {
    obj.iter().find_map(|(k, v)| (k == key).then_some(v))
}

fn read_f32_array<const N: usize>(value: Option<&JsonValue>) -> Option<[f32; N]> {
    let arr = value?.as_array()?;
    if arr.len() != N {
        return None;
    }
    let mut out = [0.0_f32; N];
    for (slot, item) in out.iter_mut().zip(arr.iter()) {
        *slot = item.as_f64()? as f32;
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Minimal zero-dependency JSON parser for glTF metadata
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum JsonValue {
    Null,
    Bool,
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    fn as_object(&self) -> Option<&[(String, JsonValue)]> {
        match self {
            Self::Object(entries) => Some(entries),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&Vec<JsonValue>> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn parse(mut self) -> Result<JsonValue, String> {
        let value = self.parse_value()?;
        self.skip_ws();
        if self.pos != self.bytes.len() {
            return Err(format!("unexpected trailing JSON content at byte {}", self.pos));
        }
        Ok(value)
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\n' | b'\r' | b'\t') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<JsonValue, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JsonValue::String),
            Some(b't') => self.expect_literal(b"true", JsonValue::Bool),
            Some(b'f') => self.expect_literal(b"false", JsonValue::Bool),
            Some(b'n') => self.expect_literal(b"null", JsonValue::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(other) => Err(format!(
                "unexpected JSON byte '{}' at offset {}",
                other as char, self.pos
            )),
            None => Err("unexpected end of JSON input".to_string()),
        }
    }

    fn expect_literal(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid JSON literal at offset {}", self.pos))
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // '{'
        self.skip_ws();
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' in JSON object at offset {}", self.pos));
            }
            self.pos += 1;
            let value = self.parse_value()?;
            entries.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                _ => return Err(format!("expected ',' or '}}' at offset {}", self.pos)),
            }
        }
    }

    fn parse_array(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err(format!("expected ',' or ']' at offset {}", self.pos)),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err(format!("expected '\"' at offset {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        while let Some(&b) = self.bytes.get(self.pos) {
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => out.push(self.parse_escape()?),
                _ => out.push(b as char),
            }
        }
        Err("unterminated JSON string".to_string())
    }

    fn parse_escape(&mut self) -> Result<char, String> {
        let Some(&esc) = self.bytes.get(self.pos) else {
            return Err("unterminated JSON escape".to_string());
        };
        self.pos += 1;
        match esc {
            b'"' => Ok('"'),
            b'\\' => Ok('\\'),
            b'/' => Ok('/'),
            b'n' => Ok('\n'),
            b'r' => Ok('\r'),
            b't' => Ok('\t'),
            b'b' => Ok('\u{0008}'),
            b'f' => Ok('\u{000C}'),
            other => Ok(other as char),
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b'-' | b'+' | b'0'..=b'9' | b'.' | b'e' | b'E') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "invalid UTF-8 in JSON number".to_string())?;
        slice
            .parse::<f64>()
            .map(JsonValue::Number)
            .map_err(|_| format!("invalid JSON number `{slice}` at offset {start}"))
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

    fn approx_eq(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn parse_obj_triangle_and_auto_computes_normal() {
        let obj = r#"
            # Simple CCW triangle in XY plane
            v 0.0 0.0 0.0
            v 2.0 0.0 0.0
            v 0.0 3.0 0.0
            f 1 2 3
        "#;
        let mesh = parse_obj_mesh(obj, WHITE).expect("valid OBJ triangle");
        assert!(mesh.is_valid());
        assert_eq!(mesh.triangle_count(), 1);
        assert_eq!(mesh.vertices.len(), 3);
        for v in &mesh.vertices {
            assert!(approx_eq(v.normal.x, 0.0, 1e-5));
            assert!(approx_eq(v.normal.y, 0.0, 1e-5));
            assert!(approx_eq(v.normal.z, 1.0, 1e-5));
            assert_eq!(v.color, WHITE);
        }
    }

    #[test]
    fn parse_obj_quad_fan_triangulation_and_explicit_normals() {
        let obj = r#"
            v -1.0 -1.0 0.0
            v  1.0 -1.0 0.0
            v  1.0  1.0 0.0
            v -1.0  1.0 0.0
            vn 0.0 0.0 -1.0
            f 1//1 2//1 3//1 4//1
        "#;
        let mesh = parse_obj_mesh(obj, WHITE).expect("valid OBJ quad");
        assert!(mesh.is_valid());
        assert_eq!(mesh.triangle_count(), 2);
        assert_eq!(mesh.vertices.len(), 6);
        for v in &mesh.vertices {
            assert!(approx_eq(v.normal.z, -1.0, 1e-5));
        }
    }

    #[test]
    fn parse_obj_supports_negative_indices_and_rejects_invalid_input() {
        let obj = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\n";
        let mesh = parse_obj_mesh(obj, WHITE).expect("negative OBJ indices");
        assert_eq!(mesh.triangle_count(), 1);

        assert!(parse_obj_mesh("# empty", WHITE).is_err());
        assert!(parse_obj_mesh("v 0 0 0\nf 1 2 3", WHITE).is_err());
        assert!(parse_obj_mesh("v 0 0 0\nv 1 0 0\nf 1 2", WHITE).is_err());
    }

    #[test]
    fn gpu_mesh_conversion_computes_bounds_and_preserves_geometry() {
        let cube = Mesh3D::cube(4.0, WHITE);
        let gpu = GpuMesh3D::from_mesh(&cube);
        assert!(gpu.is_valid());
        assert_eq!(gpu.vertices.len(), cube.vertices.len());
        assert_eq!(gpu.indices, cube.indices);
        assert_eq!(gpu.triangle_count(), 12);
        assert_eq!(gpu.bounds_min, [-2.0, -2.0, -2.0]);
        assert_eq!(gpu.bounds_max, [2.0, 2.0, 2.0]);
        assert_eq!(gpu.center(), [0.0, 0.0, 0.0]);
        assert_eq!(gpu.extents(), [4.0, 4.0, 4.0]);

        let empty = GpuMesh3D::from_mesh(&Mesh3D::default());
        assert_eq!(empty.vertices.len(), 0);
        assert_eq!(empty.bounds_min, [0.0, 0.0, 0.0]);
        assert_eq!(empty.bounds_max, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn parse_gltf_embedded_json_extracts_meshes_nodes_and_materials() {
        let gltf = r#"{
            "asset": { "version": "2.0" },
            "meshes": [
                { "name": "HeroCube", "primitives": [{ "mode": 4 }, { "mode": 4 }] }
            ],
            "nodes": [
                {
                    "name": "RootNode",
                    "mesh": 0,
                    "translation": [1.0, 2.5, -3.0],
                    "rotation": [0.0, 0.7071, 0.0, 0.7071],
                    "scale": [2.0, 2.0, 2.0]
                },
                { "name": "DefaultNode" }
            ],
            "materials": [
                {
                    "name": "BrushedSteel",
                    "pbrMetallicRoughness": {
                        "baseColorFactor": [0.8, 0.85, 0.9, 1.0],
                        "metallicFactor": 0.92,
                        "roughnessFactor": 0.28
                    }
                }
            ]
        }"#;

        let info = parse_gltf_embedded_json(gltf).expect("valid glTF JSON");
        assert_eq!(info.asset_version.as_deref(), Some("2.0"));
        assert_eq!(info.meshes.len(), 1);
        assert_eq!(info.meshes[0].name, "HeroCube");
        assert_eq!(info.meshes[0].primitive_count, 2);

        assert_eq!(info.nodes.len(), 2);
        assert_eq!(info.nodes[0].name, "RootNode");
        assert_eq!(info.nodes[0].mesh, Some(0));
        assert_eq!(info.nodes[0].translation, [1.0, 2.5, -3.0]);
        assert_eq!(info.nodes[0].scale, [2.0, 2.0, 2.0]);
        assert_eq!(info.nodes[1].translation, [0.0, 0.0, 0.0]);
        assert_eq!(info.nodes[1].rotation, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(info.nodes[1].scale, [1.0, 1.0, 1.0]);

        assert_eq!(info.materials.len(), 1);
        assert_eq!(info.materials[0].name, "BrushedSteel");
        assert_eq!(info.materials[0].base_color_factor, [0.8, 0.85, 0.9, 1.0]);
        assert!(approx_eq(info.materials[0].metallic_factor, 0.92, 1e-5));
        assert!(approx_eq(info.materials[0].roughness_factor, 0.28, 1e-5));

        assert!(parse_gltf_embedded_json("not valid json").is_err());
        assert!(parse_gltf_embedded_json("[1, 2, 3]").is_err());
    }
}
