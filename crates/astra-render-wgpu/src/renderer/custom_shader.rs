//! User-supplied WGSL custom fragment shader registry and uniform layout.
//!
//! Provides a validated, cached pipeline factory that wraps user WGSL fragment
//! snippets onto a zero-buffer fullscreen triangle vertex shader with a shared
//! [`CustomShaderUniforms`] uniform buffer at `@group(0) @binding(0)`.

use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::fmt;
use wgpu::util::DeviceExt;

/// Maximum accepted WGSL fragment snippet length (64 KiB).
pub const MAX_CUSTOM_SHADER_BYTES: usize = 64 * 1024;

/// Built-in animated multi-point organic mesh gradient fragment shader body.
pub const MESH_GRADIENT_WGSL: &str = r#"
    let t = u.time * (0.45 + u.params.x * 0.55);
    let aspect = select(1.0, u.resolution.x / max(u.resolution.y, 1.0), u.resolution.y > 0.0);
    let p = vec2<f32>(uv.x * aspect, uv.y);

    let c0 = vec2<f32>(0.25 * aspect + 0.18 * sin(t * 0.9), 0.30 + 0.20 * cos(t * 0.7));
    let c1 = vec2<f32>(0.75 * aspect + 0.16 * cos(t * 0.8), 0.35 + 0.18 * sin(t * 1.1));
    let c2 = vec2<f32>(0.50 * aspect + 0.20 * sin(t * 0.6 + 1.4), 0.75 + 0.15 * cos(t * 0.85));
    let ptr = vec2<f32>(u.pointer.x * aspect, u.pointer.y);

    let w0 = exp(-3.5 * dot(p - c0, p - c0));
    let w1 = exp(-3.5 * dot(p - c1, p - c1));
    let w2 = exp(-3.2 * dot(p - c2, p - c2));
    let wp = exp(-5.0 * dot(p - ptr, p - ptr)) * clamp(u.params.y, 0.0, 1.0);

    let col0 = vec3<f32>(0.16, 0.34, 0.92);
    let col1 = vec3<f32>(0.78, 0.24, 0.72);
    let col2 = vec3<f32>(0.10, 0.74, 0.78);
    let colp = vec3<f32>(0.98, 0.76, 0.36);

    let denom = max(w0 + w1 + w2 + wp, 0.0001);
    let mixed = (col0 * w0 + col1 * w1 + col2 * w2 + colp * wp) / denom;
    let alpha = clamp(u.intensity, 0.0, 1.0);
    return vec4<f32>(mixed, alpha);
"#;

/// Built-in procedural animated film grain fragment shader body.
pub const FILM_GRAIN_WGSL: &str = r#"
    let res = max(u.resolution, vec2<f32>(1.0, 1.0));
    let pixel = floor(uv * res);
    let frame_seed = floor(u.time * max(u.params.x, 24.0));
    let p3 = fract(vec3<f32>(pixel.xyx) * vec3<f32>(0.1031, 0.1030, 0.0973) + frame_seed * 0.0173);
    let shifted = p3 + dot(p3, p3.yzx + vec3<f32>(33.33));
    let grain = fract((shifted.x + shifted.y) * shifted.z);
    let centered = (grain - 0.5) * 2.0;
    let strength = clamp(u.intensity, 0.0, 1.0) * (0.08 + clamp(u.params.y, 0.0, 1.0) * 0.12);
    let luma = clamp(0.5 + centered * strength, 0.0, 1.0);
    return vec4<f32>(vec3<f32>(luma), abs(centered) * strength);
"#;

/// Shared WGSL header providing the uniform struct, binding, and fullscreen triangle vertex shader.
const WGSL_HEADER: &str = r#"struct CustomShaderUniforms {
    time: f32,
    intensity: f32,
    resolution: vec2<f32>,
    pointer: vec2<f32>,
    params: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> u: CustomShaderUniforms;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOutput {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let pos = positions[vertex_index];
    var out: VertexOutput;
    out.clip_position = vec4<f32>(pos, 0.0, 1.0);
    out.uv = vec2<f32>(pos.x * 0.5 + 0.5, 0.5 - pos.y * 0.5);
    return out;
}
"#;

/// Uniform block uploaded to `@group(0) @binding(0)` for every custom fragment shader.
///
/// Field ordering matches WGSL uniform buffer alignment rules with zero implicit padding:
/// `time` (0), `intensity` (4), `resolution` (8), `pointer` (16), `params` (24) = 32 bytes.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct CustomShaderUniforms {
    pub time: f32,
    pub intensity: f32,
    pub resolution: [f32; 2],
    pub pointer: [f32; 2],
    pub params: [f32; 2],
}

impl Default for CustomShaderUniforms {
    fn default() -> Self {
        Self {
            time: 0.0,
            intensity: 1.0,
            resolution: [1.0, 1.0],
            pointer: [0.5, 0.5],
            params: [0.0, 0.0],
        }
    }
}

/// Validation or compilation error returned by [`CustomShaderRegistry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomShaderError {
    EmptySource,
    SourceTooLarge { bytes: usize, max_bytes: usize },
    UnbalancedDelimiters { delimiter: char },
    MissingReturnStatement,
}

impl fmt::Display for CustomShaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySource => write!(f, "custom WGSL fragment source is empty"),
            Self::SourceTooLarge { bytes, max_bytes } => {
                write!(
                    f,
                    "custom WGSL fragment source is {bytes} bytes (max {max_bytes})"
                )
            }
            Self::UnbalancedDelimiters { delimiter } => {
                write!(f, "unbalanced '{delimiter}' delimiter in custom WGSL source")
            }
            Self::MissingReturnStatement => {
                write!(f, "custom WGSL fragment source must contain a `return` statement")
            }
        }
    }
}

impl std::error::Error for CustomShaderError {}

/// Validates a user-supplied WGSL fragment snippet before compilation.
pub fn validate_fragment_body(wgsl_fragment_body: &str) -> Result<(), CustomShaderError> {
    let trimmed = wgsl_fragment_body.trim();
    if trimmed.is_empty() {
        return Err(CustomShaderError::EmptySource);
    }
    if wgsl_fragment_body.len() > MAX_CUSTOM_SHADER_BYTES {
        return Err(CustomShaderError::SourceTooLarge {
            bytes: wgsl_fragment_body.len(),
            max_bytes: MAX_CUSTOM_SHADER_BYTES,
        });
    }
    check_balanced_delimiters(trimmed)?;
    if !trimmed.contains("return") {
        return Err(CustomShaderError::MissingReturnStatement);
    }
    Ok(())
}

fn check_balanced_delimiters(src: &str) -> Result<(), CustomShaderError> {
    let mut brace_depth: i32 = 0;
    let mut paren_depth: i32 = 0;
    for ch in src.chars() {
        match ch {
            '{' => brace_depth += 1,
            '}' => {
                brace_depth -= 1;
                if brace_depth < 0 {
                    return Err(CustomShaderError::UnbalancedDelimiters { delimiter: '}' });
                }
            }
            '(' => paren_depth += 1,
            ')' => {
                paren_depth -= 1;
                if paren_depth < 0 {
                    return Err(CustomShaderError::UnbalancedDelimiters { delimiter: ')' });
                }
            }
            _ => {}
        }
    }
    if brace_depth != 0 {
        return Err(CustomShaderError::UnbalancedDelimiters { delimiter: '{' });
    }
    if paren_depth != 0 {
        return Err(CustomShaderError::UnbalancedDelimiters { delimiter: '(' });
    }
    Ok(())
}

/// Builds a complete WGSL module combining the fullscreen vertex shader, uniform block,
/// and validated user fragment body.
pub fn build_wgsl_source(wgsl_fragment_body: &str) -> Result<String, CustomShaderError> {
    validate_fragment_body(wgsl_fragment_body)?;
    let trimmed = wgsl_fragment_body.trim();
    let mut out = String::with_capacity(WGSL_HEADER.len() + trimmed.len() + 128);
    out.push_str(WGSL_HEADER);
    out.push('\n');
    if trimmed.contains("fn fs_main") {
        out.push_str(trimmed);
        out.push('\n');
    } else {
        out.push_str("@fragment\nfn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {\n");
        out.push_str("    let uv = in.uv;\n");
        out.push_str(trimmed);
        out.push_str("\n}\n");
    }
    Ok(out)
}

fn hash_source(format: wgpu::TextureFormat, body: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    mix(format!("{format:?}").as_bytes());
    mix(&[0xff]);
    mix(body.as_bytes());
    hash
}

struct CachedCustomPipeline {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    source_hash: u64,
}

/// Validates, compiles, and caches custom WGSL fragment pipelines keyed by shader ID.
#[derive(Default)]
pub struct CustomShaderRegistry {
    pipelines: HashMap<String, CachedCustomPipeline>,
}

impl CustomShaderRegistry {
    /// Creates an empty shader registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of cached pipelines in this registry.
    #[must_use]
    pub fn len(&self) -> usize {
        self.pipelines.len()
    }

    /// Returns `true` when no custom shader pipelines are cached.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pipelines.is_empty()
    }

    /// Returns `true` if a pipeline with `id` is cached.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        self.pipelines.contains_key(id)
    }

    /// Fetches a previously compiled pipeline by `id`.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&wgpu::RenderPipeline> {
        self.pipelines.get(id).map(|entry| &entry.pipeline)
    }

    /// Fetches the `@group(0)` uniform bind group layout for a cached pipeline.
    #[must_use]
    pub fn bind_group_layout(&self, id: &str) -> Option<&wgpu::BindGroupLayout> {
        self.pipelines.get(id).map(|entry| &entry.bind_group_layout)
    }

    /// Removes a cached pipeline by `id`.
    pub fn remove(&mut self, id: &str) -> bool {
        self.pipelines.remove(id).is_some()
    }

    /// Clears all cached pipelines.
    pub fn clear(&mut self) {
        self.pipelines.clear();
    }

    /// Validates, compiles, and caches a fullscreen custom fragment pipeline under `id`.
    ///
    /// If `id` is already cached with the same `format` and `wgsl_fragment_body`, returns
    /// the existing pipeline without recompiling.
    pub fn create_pipeline(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        id: impl Into<String>,
        wgsl_fragment_body: &str,
    ) -> Result<&wgpu::RenderPipeline, CustomShaderError> {
        let id = id.into();
        let source_hash = hash_source(format, wgsl_fragment_body);

        let is_hit = self
            .pipelines
            .get(&id)
            .is_some_and(|entry| entry.source_hash == source_hash);

        if !is_hit {
            let wgsl_source = build_wgsl_source(wgsl_fragment_body)?;
            let cached = compile_pipeline(device, format, &id, &wgsl_source, source_hash);
            self.pipelines.insert(id.clone(), cached);
        }

        Ok(&self.pipelines[&id].pipeline)
    }

    /// Creates a GPU uniform buffer initialized with `uniforms`.
    #[must_use]
    pub fn create_uniform_buffer(
        device: &wgpu::Device,
        uniforms: &CustomShaderUniforms,
    ) -> wgpu::Buffer {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("astra-custom-shader-uniforms"),
            contents: bytemuck::bytes_of(uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        })
    }

    /// Creates a `@group(0)` bind group binding `uniform_buffer` for cached shader `id`.
    #[must_use]
    pub fn create_uniform_bind_group(
        &self,
        device: &wgpu::Device,
        id: &str,
        uniform_buffer: &wgpu::Buffer,
    ) -> Option<wgpu::BindGroup> {
        let layout = self.bind_group_layout(id)?;
        Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("astra-custom-shader-bg"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        }))
    }
}

fn compile_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    id: &str,
    wgsl_source: &str,
    source_hash: u64,
) -> CachedCustomPipeline {
    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("astra-custom-shader-bgl"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: std::num::NonZeroU64::new(
                    std::mem::size_of::<CustomShaderUniforms>() as u64,
                ),
            },
            count: None,
        }],
    });
    let module_label = format!("astra-custom-shader-{id}");
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(&module_label),
        source: wgpu::ShaderSource::Wgsl(wgsl_source.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("astra-custom-shader-layout"),
        bind_group_layouts: &[&bind_group_layout],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(&module_label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    });
    CachedCustomPipeline {
        pipeline,
        bind_group_layout,
        source_hash,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{align_of, offset_of, size_of};

    #[test]
    fn custom_shader_uniforms_layout_matches_wgsl_alignment() {
        assert_eq!(size_of::<CustomShaderUniforms>(), 32);
        assert_eq!(size_of::<CustomShaderUniforms>() % 16, 0);
        assert_eq!(align_of::<CustomShaderUniforms>(), 4);
        assert_eq!(offset_of!(CustomShaderUniforms, time), 0);
        assert_eq!(offset_of!(CustomShaderUniforms, intensity), 4);
        assert_eq!(offset_of!(CustomShaderUniforms, resolution), 8);
        assert_eq!(offset_of!(CustomShaderUniforms, pointer), 16);
        assert_eq!(offset_of!(CustomShaderUniforms, params), 24);

        let uniforms = CustomShaderUniforms {
            time: 1.5,
            intensity: 0.75,
            resolution: [1920.0, 1080.0],
            pointer: [0.25, 0.5],
            params: [0.1, 0.9],
        };
        let bytes = bytemuck::bytes_of(&uniforms);
        assert_eq!(bytes.len(), 32);
        let decoded: &CustomShaderUniforms = bytemuck::from_bytes(bytes);
        assert_eq!(*decoded, uniforms);
    }

    #[test]
    fn build_wgsl_source_wraps_builtin_presets() {
        for preset in [MESH_GRADIENT_WGSL, FILM_GRAIN_WGSL] {
            let wgsl = build_wgsl_source(preset).expect("builtin preset must validate");
            assert!(wgsl.contains("struct CustomShaderUniforms"));
            assert!(wgsl.contains("@group(0) @binding(0)"));
            assert!(wgsl.contains("fn vs_main"));
            assert!(wgsl.contains("fn fs_main(in: VertexOutput) -> @location(0) vec4<f32>"));
            assert!(wgsl.contains("let uv = in.uv;"));
        }
    }

    #[test]
    fn build_wgsl_source_accepts_explicit_fs_main() {
        let custom = "@fragment fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> { return vec4<f32>(in.uv, 0.0, 1.0); }";
        let wgsl = build_wgsl_source(custom).expect("explicit fs_main should validate");
        assert_eq!(wgsl.matches("fn fs_main").count(), 1);
    }

    #[test]
    fn validate_fragment_body_rejects_invalid_inputs() {
        assert_eq!(
            validate_fragment_body("   \n\t "),
            Err(CustomShaderError::EmptySource)
        );
        assert_eq!(
            validate_fragment_body("let x = vec4<f32>(1.0);"),
            Err(CustomShaderError::MissingReturnStatement)
        );
        assert_eq!(
            validate_fragment_body("return vec4<f32>(1.0, 0.0, 0.0, 1.0;"),
            Err(CustomShaderError::UnbalancedDelimiters { delimiter: '(' })
        );
        assert_eq!(
            validate_fragment_body("if (true) { return vec4<f32>(1.0);"),
            Err(CustomShaderError::UnbalancedDelimiters { delimiter: '{' })
        );
        let oversized = format!("return vec4<f32>(1.0); {}", " ".repeat(MAX_CUSTOM_SHADER_BYTES));
        assert!(matches!(
            validate_fragment_body(&oversized),
            Err(CustomShaderError::SourceTooLarge { .. })
        ));
    }

    #[test]
    fn registry_starts_empty_and_hashes_format_and_source() {
        let registry = CustomShaderRegistry::new();
        assert!(registry.is_empty());
        assert_eq!(registry.len(), 0);
        assert!(!registry.contains("mesh"));

        let h1 = hash_source(wgpu::TextureFormat::Bgra8UnormSrgb, MESH_GRADIENT_WGSL);
        let h2 = hash_source(wgpu::TextureFormat::Rgba8UnormSrgb, MESH_GRADIENT_WGSL);
        let h3 = hash_source(wgpu::TextureFormat::Bgra8UnormSrgb, FILM_GRAIN_WGSL);
        assert_ne!(h1, h2);
        assert_ne!(h1, h3);
    }
}
