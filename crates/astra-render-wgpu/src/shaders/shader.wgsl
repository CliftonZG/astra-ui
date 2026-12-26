// Clean UI-only SDF + Swash R8 glyph-atlas shader (never binds composed_tex).

@group(0) @binding(0)
var atlas_tex: texture_2d<f32>;

@group(0) @binding(1)
var atlas_samp: sampler;

struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) rect_half_size: vec2<f32>,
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

    if mode == 3 {
        let coverage = clamp(textureSample(atlas_tex, atlas_samp, in.uv).r, 0.0, 1.0);
        // Luminance-aware stem darkening matching macOS CoreText in linear color space.
        let lum = dot(in.color.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        let gamma = mix(1.06, 0.82, smoothstep(0.04, 0.55, lum));
        let cov_corr = pow(coverage, gamma);
        return vec4<f32>(in.color.rgb, in.color.a * cov_corr);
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

    if mode == 4 || mode == 5 {
        let packed = in.params.w;
        let cx_u = floor(packed / 2048.0);
        let cy_u = packed - cx_u * 2048.0;
        let center_uv = vec2<f32>(cx_u / 1024.0, cy_u / 1024.0);
        let dist = length((in.uv - center_uv) * in.rect_half_size * 2.0);
        let rr = max(1.0, in.params.y);
        let falloff = select(
            1.0 - smoothstep(rr * 0.72, rr, dist),
            1.0 - smoothstep(0.0, rr, dist),
            mode == 5,
        );
        let clip = 1.0 - smoothstep(-0.6, 0.6, d);
        return vec4<f32>(in.color.rgb, in.color.a * falloff * clip);
    }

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
