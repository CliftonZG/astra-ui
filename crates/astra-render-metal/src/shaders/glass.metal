#include <metal_stdlib>
using namespace metal;

struct GlassInstanceIn {
    float4 rect_ndc [[attribute(0)]];       // x0, y0, x1, y1
    float4 screen_uv_rect [[attribute(1)]]; // u0, v0, u1, v1
    float4 tint [[attribute(2)]];
    float2 rect_half_size [[attribute(3)]];
    float4 params0 [[attribute(4)]];        // radius, refraction, dispersion, rim_light
    float4 params1 [[attribute(5)]];        // thickness, saturation, mode, blur radius in pixels
};

struct GlassVertexOut {
    float4 clip_pos [[position]];
    float2 uv;
    float2 screen_uv;
    float4 tint;
    float2 rect_half_size;
    float4 params0;
    float4 params1;
};

static inline float sd_rounded_box(float2 p, float2 b, float r) {
    float2 q = abs(p) - b + float2(r, r);
    return length(max(q, float2(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

static inline float2 sd_normal(float2 p, float2 b, float r) {
    const float e = 0.75;
    float dx = sd_rounded_box(p + float2(e, 0.0), b, r) - sd_rounded_box(p - float2(e, 0.0), b, r);
    float dy = sd_rounded_box(p + float2(0.0, e), b, r) - sd_rounded_box(p - float2(0.0, e), b, r);
    float2 g = float2(dx, dy);
    return g / max(length(g), 0.0001);
}

static inline float3 apply_saturation(float3 col, float sat) {
    float luma = dot(col, float3(0.2126, 0.7152, 0.0722));
    return clamp(mix(float3(luma), col, sat), float3(0.0), float3(1.0));
}

static inline float hash12(float2 p) {
    float h = dot(p, float2(127.1, 311.7));
    return fract(sin(h) * 43758.5453123);
}

vertex GlassVertexOut vs_glass(GlassInstanceIn in [[stage_in]], uint vid [[vertex_id]]) {
    float2 t = float2((vid & 1) ? 1.0 : 0.0, (vid & 2) ? 1.0 : 0.0);
    GlassVertexOut out;
    out.clip_pos = float4(mix(in.rect_ndc.xy, in.rect_ndc.zw, t), 0.0, 1.0);
    out.uv = t;
    out.screen_uv = mix(in.screen_uv_rect.xy, in.screen_uv_rect.zw, t);
    out.tint = in.tint;
    out.rect_half_size = in.rect_half_size;
    out.params0 = in.params0;
    out.params1 = in.params1;
    return out;
}

fragment float4 fs_glass(
    GlassVertexOut in [[stage_in]],
    texture2d<float> backdrop_tex [[texture(0)]],
    texture2d<float> blurred_tex [[texture(1)]],
    texture2d<float> shallow_tex [[texture(2)]],
    sampler glass_samp [[sampler(0)]],
    constant float4& uv_scale [[buffer(0)]]
) {
    float2 local = (in.uv * 2.0 - float2(1.0, 1.0)) * in.rect_half_size;
    float r = clamp(in.params0.x, 0.0, min(in.rect_half_size.x, in.rect_half_size.y));
    float refraction = in.params0.y;
    float dispersion = in.params0.z;
    float rim_light = in.params0.w;
    float thickness = max(4.0, in.params1.x);
    float saturation = max(0.0, in.params1.y);
    bool is_liquid = in.params1.z > 0.5;

    float d = sd_rounded_box(local, in.rect_half_size, r);
    float aa = max(fwidth(d), 0.001);
    float mask = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, d);
    if (mask <= 0.001) {
        discard_fragment();
    }

    float depth = max(-d, 0.0);
    float rim_curve = is_liquid ? pow(max(1.0 - depth / thickness, 0.0), 2.0) : 0.0;
    float smooth_r = clamp(max(r, thickness * 0.85), 0.0, min(in.rect_half_size.x, in.rect_half_size.y));
    float2 n = sd_normal(local, in.rect_half_size, smooth_r);

    float2 tex_dims = float2(float(backdrop_tex.get_width()), float(backdrop_tex.get_height()));
    float2 bend = n * rim_curve / max(tex_dims, float2(1.0));
    float2 uv = in.screen_uv * uv_scale.xy - bend * refraction;
    float radius = max(in.params1.w, 0.0);

    float3 deep = blurred_tex.sample(glass_samp, uv, level(0.0)).rgb;
    float3 bg = deep;
    if (radius < 32.0 || rim_curve > 0.001) {
        float3 near = shallow_tex.sample(glass_samp, uv, level(0.0)).rgb;
        if (rim_curve > 0.001 && dispersion != 0.0) {
            near.r = shallow_tex.sample(glass_samp, uv + bend * dispersion, level(0.0)).r;
            near.b = shallow_tex.sample(glass_samp, uv - bend * dispersion, level(0.0)).b;
        }
        if (radius < 6.0) {
            near = mix(backdrop_tex.sample(glass_samp, uv, level(0.0)).rgb, near, radius / 6.0);
        }
        bg = mix(near, deep, smoothstep(6.0, 32.0, radius) * (1.0 - 0.8 * rim_curve));
    }

    float3 vibrant = apply_saturation(bg, saturation);
    float3 tinted = mix(vibrant, in.tint.rgb, clamp(in.tint.a, 0.0, 1.0));

    float light = dot(n, normalize(float2(-0.56, -0.83)));
    float glint = pow(max(light, 0.0), 5.0) + 0.55 * pow(max(-light, 0.0), 7.0);
    float lip = 1.0 - smoothstep(0.65 - aa * 0.5, 0.65 + aa * 0.5, depth);
    float sheen = is_liquid ? (0.012 * pow(1.0 - in.uv.y, 2.0)) : 0.0;
    float highlight = (lip * (0.065 + 0.52 * glint) + 0.026 * rim_curve * glint + sheen) * rim_light;
    float3 shaded = tinted * (1.0 - 0.12 * rim_curve * (1.0 - light));

    float dither = (hash12(in.clip_pos.xy) - 0.5) * (1.0 / 255.0);
    float3 final_rgb = clamp(shaded + float3(highlight + dither), float3(0.0), float3(1.0));
    return float4(final_rgb, mask);
}
