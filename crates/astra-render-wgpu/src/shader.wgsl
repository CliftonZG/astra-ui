// Unified SDF rounded-rect / border / soft-shadow + R8 glyph-atlas + offscreen blit shader.

@group(0) @binding(0)
var atlas_tex: texture_2d<f32>;

@group(0) @binding(1)
var atlas_samp: sampler;

@group(1) @binding(0)
var composed_tex: texture_2d<f32>;

@group(1) @binding(1)
var composed_samp: sampler;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) rect_half_size: vec2<f32>,
    // params = (radius, border_width_or_blur, mode, unused)
    // mode: 0 = SDF fill, 1 = SDF border, 2 = soft shadow, 3 = glyph atlas, 4 = offscreen blit
    @location(4) params: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) rect_half_size: vec2<f32>,
    @location(3) params: vec4<f32>,
}

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = vec4<f32>(in.position, 0.0, 1.0);
    out.color = in.color;
    out.uv = in.uv;
    out.rect_half_size = in.rect_half_size;
    out.params = in.params;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let mode = i32(in.params.z + 0.5);

    if mode == 4 {
        // Direct blit from retained offscreen composed layer texture to swapchain.
        return textureSample(composed_tex, composed_samp, in.uv);
    }

    if mode == 3 {
        let coverage = textureSample(atlas_tex, atlas_samp, in.uv).r;
        return vec4<f32>(in.color.rgb, in.color.a * coverage);
    }

    let local = (in.uv * 2.0 - vec2<f32>(1.0, 1.0)) * in.rect_half_size;
    let r = clamp(in.params.x, 0.0, min(in.rect_half_size.x, in.rect_half_size.y));

    if mode == 2 {
        let blur = max(1.0, in.params.y);
        let d = sd_rounded_box(local, max(vec2<f32>(1.0, 1.0), in.rect_half_size - vec2<f32>(blur, blur)), r);
        let alpha = 1.0 - smoothstep(-blur * 0.2, blur, d);
        return vec4<f32>(in.color.rgb, in.color.a * alpha * alpha);
    }

    let d = sd_rounded_box(local, in.rect_half_size, r);

    if mode == 1 {
        let bw = max(0.75, in.params.y);
        let outer = 1.0 - smoothstep(-0.6, 0.6, d);
        let inner = 1.0 - smoothstep(-0.6, 0.6, d + bw);
        let alpha = clamp(outer - inner, 0.0, 1.0);
        return vec4<f32>(in.color.rgb, in.color.a * alpha);
    }

    let alpha = 1.0 - smoothstep(-0.6, 0.6, d);
    return vec4<f32>(in.color.rgb, in.color.a * alpha);
}
