// Dual Kawase 4-tap downsample + 8-tap upsample shader for cached backdrop glass blur.

struct Uniforms {
    texel_offset: vec4<f32>,
}

@group(0) @binding(0)
var src_tex: texture_2d<f32>;

@group(0) @binding(1)
var src_samp: sampler;

@group(0) @binding(2)
var<uniform> u: Uniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = positions[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

@fragment
fn fs_down(in: VsOut) -> @location(0) vec4<f32> {
    let o = u.texel_offset.xy;
    var sum = textureSample(src_tex, src_samp, in.uv) * 4.0;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(-o.x, -o.y));
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(o.x, -o.y));
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(-o.x, o.y));
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(o.x, o.y));
    return sum / 8.0;
}

@fragment
fn fs_up(in: VsOut) -> @location(0) vec4<f32> {
    let o = u.texel_offset.xy;
    var sum = textureSample(src_tex, src_samp, in.uv + vec2<f32>(-o.x * 2.0, 0.0));
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(-o.x, o.y)) * 2.0;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(0.0, o.y * 2.0));
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(o.x, o.y)) * 2.0;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(o.x * 2.0, 0.0));
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(o.x, -o.y)) * 2.0;
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(0.0, -o.y * 2.0));
    sum += textureSample(src_tex, src_samp, in.uv + vec2<f32>(-o.x, -o.y)) * 2.0;
    return sum / 12.0;
}
