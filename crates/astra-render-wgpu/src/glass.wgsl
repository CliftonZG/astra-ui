// Single-pass Frosted & Apple-style Liquid Glass shader sampling cached backdrop & Kawase blur.

@group(0) @binding(0)
var backdrop_tex: texture_2d<f32>;

@group(0) @binding(1)
var blurred_tex: texture_2d<f32>;

@group(0) @binding(2)
var glass_samp: sampler;

struct GlassInput {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) screen_uv: vec2<f32>,
    @location(3) tint: vec4<f32>,
    @location(4) rect_half_size: vec2<f32>,
    @location(5) params0: vec4<f32>, // radius, refraction, dispersion, rim_light
    @location(6) params1: vec4<f32>, // thickness, saturation, mode (0=frosted, 1=liquid), unused
}

struct GlassOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) screen_uv: vec2<f32>,
    @location(2) tint: vec4<f32>,
    @location(3) rect_half_size: vec2<f32>,
    @location(4) params0: vec4<f32>,
    @location(5) params1: vec4<f32>,
}

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn sd_normal(p: vec2<f32>, b: vec2<f32>, r: f32) -> vec2<f32> {
    let e = 0.75;
    let dx = sd_rounded_box(p + vec2<f32>(e, 0.0), b, r) - sd_rounded_box(p - vec2<f32>(e, 0.0), b, r);
    let dy = sd_rounded_box(p + vec2<f32>(0.0, e), b, r) - sd_rounded_box(p - vec2<f32>(0.0, e), b, r);
    let g = vec2<f32>(dx, dy);
    let len = max(length(g), 0.0001);
    return g / len;
}

fn apply_saturation(col: vec3<f32>, sat: f32) -> vec3<f32> {
    let luma = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    return clamp(mix(vec3<f32>(luma, luma, luma), col, sat), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn hash12(p: vec2<f32>) -> f32 {
    let h = dot(p, vec2<f32>(127.1, 311.7));
    return fract(sin(h) * 43758.5453123);
}

@vertex
fn vs_main(in: GlassInput) -> GlassOutput {
    var out: GlassOutput;
    out.clip_pos = vec4<f32>(in.pos, 0.0, 1.0);
    out.uv = in.uv;
    out.screen_uv = in.screen_uv;
    out.tint = in.tint;
    out.rect_half_size = in.rect_half_size;
    out.params0 = in.params0;
    out.params1 = in.params1;
    return out;
}

@fragment
fn fs_main(in: GlassOutput) -> @location(0) vec4<f32> {
    let local = (in.uv * 2.0 - vec2<f32>(1.0, 1.0)) * in.rect_half_size;
    let r = clamp(in.params0.x, 0.0, min(in.rect_half_size.x, in.rect_half_size.y));
    let refraction = in.params0.y;
    let dispersion = in.params0.z;
    let rim_light = in.params0.w;
    let thickness = max(4.0, in.params1.x);
    let saturation = max(0.0, in.params1.y);
    let is_liquid = in.params1.z > 0.5;

    let d = sd_rounded_box(local, in.rect_half_size, r);
    let mask = 1.0 - smoothstep(-0.7, 0.7, d);
    if mask <= 0.001 {
        discard;
    }

    var uv_sample = in.screen_uv;
    let rim_t = smoothstep(-thickness, 0.0, d);
    let rim_curve = rim_t * rim_t;
    // Use a softened corner radius for the normal so bevel lighting bends smoothly without 45° creases.
    let smooth_r = clamp(max(r, thickness * 0.85), 0.0, min(in.rect_half_size.x, in.rect_half_size.y));
    let n = sd_normal(local, in.rect_half_size, smooth_r);

    var bg: vec3<f32>;
    if is_liquid {
        let dims = vec2<f32>(textureDimensions(backdrop_tex));
        let inv = vec2<f32>(1.0) / max(dims, vec2<f32>(1.0));
        let lens = -n * (refraction * rim_curve) * inv;
        uv_sample = clamp(in.screen_uv + lens, vec2<f32>(0.001), vec2<f32>(0.999));

        let disp_off = n * (dispersion * rim_curve) * inv * 1.6;
        let blur_r = textureSample(blurred_tex, glass_samp, clamp(uv_sample + disp_off, vec2<f32>(0.001), vec2<f32>(0.999))).r;
        let blur_g = textureSample(blurred_tex, glass_samp, uv_sample).g;
        let blur_b = textureSample(blurred_tex, glass_samp, clamp(uv_sample - disp_off, vec2<f32>(0.001), vec2<f32>(0.999))).b;
        let blurred = vec3<f32>(blur_r, blur_g, blur_b);
        let crisp = textureSample(backdrop_tex, glass_samp, uv_sample).rgb;
        // Clearer refractive sheen along the curved bevel, smoother frost inside the center.
        bg = mix(blurred, crisp, rim_curve * 0.34);
    } else {
        bg = textureSample(blurred_tex, glass_samp, clamp(uv_sample, vec2<f32>(0.001), vec2<f32>(0.999))).rgb;
    }

    let vibrant = apply_saturation(bg, saturation);
    let tinted = mix(vibrant, in.tint.rgb, clamp(in.tint.a, 0.0, 1.0));

    // Directional Fresnel specular highlight strictly along the curved rim + crisp 1.5px edge.
    let light_dir = normalize(vec2<f32>(-0.55, -0.83));
    let fresnel = pow(rim_t, 3.0);
    let spec = clamp(dot(n, light_dir) * 0.5 + 0.5, 0.0, 1.0);
    let edge_line = smoothstep(-1.5, 0.0, d) * mask;
    let bg_luma = dot(tinted, vec3<f32>(0.2126, 0.7152, 0.0722));
    // In Light Mode (bright surfaces), add a delicate dark hairline along the lower-right rim for crisp separation.
    let light_mode_hairline = select(0.0, -0.09 * edge_line * (1.0 - spec * 0.65), bg_luma > 0.55);
    let highlight = (fresnel * spec * 0.28 + edge_line * (0.18 + spec * 0.38)) * rim_light + light_mode_hairline;

    let dither = (hash12(in.clip_pos.xy) - 0.5) * (1.0 / 255.0);
    let final_rgb = clamp(tinted + vec3<f32>(highlight + dither), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(final_rgb, mask);
}
