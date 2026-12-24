// Rounded-corner SDF textured image shader for cached RGBA8 GPU images.

@group(0) @binding(0)
var image_tex: texture_2d<f32>;

@group(0) @binding(1)
var image_samp: sampler;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) rect_half_size: vec2<f32>,
    @location(3) params: vec4<f32>, // (radius, opacity, 0, 0)
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) rect_half_size: vec2<f32>,
    @location(2) params: vec4<f32>,
}

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = vec4<f32>(in.position, 0.0, 1.0);
    out.uv = in.uv;
    out.rect_half_size = in.rect_half_size;
    out.params = in.params;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let local = (in.uv * 2.0 - vec2<f32>(1.0, 1.0)) * in.rect_half_size;
    let r = clamp(in.params.x, 0.0, min(in.rect_half_size.x, in.rect_half_size.y));
    let d = sd_rounded_box(local, in.rect_half_size, r);
    let mask = 1.0 - smoothstep(-0.6, 0.6, d);
    let texel = textureSample(image_tex, image_samp, in.uv);
    return vec4<f32>(texel.rgb, texel.a * in.params.y * mask);
}
