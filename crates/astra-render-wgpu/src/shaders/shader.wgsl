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

// Continuous-curvature superellipse (squircle) SDF.
// `smoothing` in 0.0..=1.0 morphs from circular arc (n=2.0) to Apple-style squircle (n=4.5).
fn sd_squircle(p: vec2<f32>, b: vec2<f32>, r: f32, smoothing: f32) -> f32 {
    let n = 2.0 + clamp(smoothing, 0.0, 1.0) * 2.5;
    let q = abs(p) - b + vec2<f32>(r, r);
    let corner = max(q, vec2<f32>(0.0, 0.0));
    let lp = pow(pow(corner.x, n) + pow(corner.y, n), 1.0 / n);
    return lp + min(max(q.x, q.y), 0.0) - r;
}

// Deterministic per-pixel hash for anti-banding procedural film grain.
fn hash21(p: vec2<f32>, seed: f32) -> f32 {
    var q = fract((p + vec2<f32>(seed * 17.3, seed * 31.7)) * vec2<f32>(0.1031, 0.1030));
    q = q + vec2<f32>(dot(q, q.yx + vec2<f32>(33.33, 33.33)));
    return fract((q.x + q.y) * q.x);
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
        // The glyph atlas has one mip level. Explicit LOD avoids derivatives in this per-fragment branch.
        let coverage = clamp(textureSampleLevel(atlas_tex, atlas_samp, in.uv, 0.0).r, 0.0, 1.0);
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

    // Mode 6: native continuous-curvature squircle fill.
    if mode == 6 {
        let smoothing = in.params.y;
        let d = sd_squircle(local, in.rect_half_size, r, smoothing);
        let alpha = 1.0 - smoothstep(-0.6, 0.6, d);
        return vec4<f32>(in.color.rgb, in.color.a * alpha);
    }

    let d = sd_rounded_box(local, in.rect_half_size, r);

    // Mode 7: true inset inner shadow / inner glow clipped inside rounded rect.
    if mode == 7 {
        let blur = max(1.0, in.params.y);
        let clip = 1.0 - smoothstep(-0.6, 0.6, d);
        let rim = 1.0 - smoothstep(0.0, blur, -d);
        return vec4<f32>(in.color.rgb, in.color.a * rim * rim * clip);
    }

    // Mode 8: procedural film-grain anti-banding overlay.
    if mode == 8 {
        let clip = 1.0 - smoothstep(-0.6, 0.6, d);
        let n = hash21(in.clip_position.xy, in.params.y);
        let shade = select(0.0, 1.0, n >= 0.5);
        let strength = abs(n - 0.5) * 2.0 * in.color.a * clip;
        return vec4<f32>(shade, shade, shade, strength);
    }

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
