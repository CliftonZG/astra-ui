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
