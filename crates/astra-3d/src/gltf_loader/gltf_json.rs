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

