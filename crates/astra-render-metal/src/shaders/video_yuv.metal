#include <metal_stdlib>
using namespace metal;

struct VideoInstance {
    float4 rect_ndc [[attribute(0)]];
    float4 uv_rect [[attribute(1)]];
    float2 half_size [[attribute(2)]];
    // (radius, opacity, color_space: 0=BT.709 1=BT.601, range: 0=Limited 1=Full)
    float4 params [[attribute(3)]];
};

struct VideoVarying {
    float4 position [[position]];
    float2 local_uv;
    float2 video_uv;
    float2 half_size;
    float4 params;
};

static inline float video_rounded_mask(float2 local_uv, float2 half_size, float radius) {
    float2 p = (local_uv - 0.5) * 2.0 * half_size;
    float r = min(radius, min(half_size.x, half_size.y));
    float2 q = abs(p) - half_size + r;
    float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    float aa = max(fwidth(dist), 0.001);
    return 1.0 - smoothstep(-aa * 0.5, aa * 0.5, dist);
}

static inline float video_srgb_to_linear_ch(float c) {
    float v = clamp(c, 0.0, 1.0);
    return (v <= 0.04045) ? (v / 12.92) : pow((v + 0.055) / 1.055, 2.4);
}

static inline float3 video_yuv_to_linear_rgb(
    float y_raw,
    float u_raw,
    float v_raw,
    float color_space,
    float range_mode
) {
    bool is_full = range_mode > 0.5;
    bool is_bt601 = color_space > 0.5;

    float y = y_raw;
    float cb = u_raw - 0.5;
    float cr = v_raw - 0.5;

    if (!is_full) {
        y = max(0.0, (y_raw - 0.0627451) * 1.16438356);
        cb = (u_raw - 0.5019608) * 1.13839286;
        cr = (v_raw - 0.5019608) * 1.13839286;
    }

    float3 srgb;
    if (is_bt601) {
        srgb = float3(
            y + 1.402 * cr,
            y - 0.344136 * cb - 0.714136 * cr,
            y + 1.772 * cb
        );
    } else {
        srgb = float3(
            y + 1.5748 * cr,
            y - 0.187324 * cb - 0.468124 * cr,
            y + 1.8556 * cb
        );
    }
    return float3(
        video_srgb_to_linear_ch(srgb.r),
        video_srgb_to_linear_ch(srgb.g),
        video_srgb_to_linear_ch(srgb.b)
    );
}

static inline bool video_uv_outside(float2 uv) {
    return uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0;
}

vertex VideoVarying vs_video(VideoInstance inst [[stage_in]], uint vid [[vertex_id]]) {
    float2 t = float2((vid & 1) ? 1.0 : 0.0, (vid & 2) ? 1.0 : 0.0);
    VideoVarying out;
    out.position = float4(mix(inst.rect_ndc.xy, inst.rect_ndc.zw, t), 0.0, 1.0);
    out.local_uv = t;
    out.video_uv = mix(inst.uv_rect.xy, inst.uv_rect.zw, t);
    out.half_size = inst.half_size;
    out.params = inst.params;
    return out;
}

fragment float4 fs_video_nv12(
    VideoVarying in [[stage_in]],
    texture2d<float> y_tex [[texture(0)]],
    texture2d<float> uv_tex [[texture(1)]],
    sampler video_samp [[sampler(0)]]
) {
    float mask = video_rounded_mask(in.local_uv, in.half_size, in.params.x);
    float alpha = in.params.y * mask;
    float2 clamped = clamp(in.video_uv, float2(0.0), float2(1.0));
    float y = y_tex.sample(video_samp, clamped).r;
    float2 uv = uv_tex.sample(video_samp, clamped).rg;
    if (video_uv_outside(in.video_uv)) {
        return float4(0.0, 0.0, 0.0, alpha);
    }
    float3 rgb = video_yuv_to_linear_rgb(y, uv.x, uv.y, in.params.z, in.params.w);
    return float4(rgb, alpha);
}

fragment float4 fs_video_i420(
    VideoVarying in [[stage_in]],
    texture2d<float> y_tex [[texture(0)]],
    texture2d<float> u_tex [[texture(1)]],
    texture2d<float> v_tex [[texture(2)]],
    sampler video_samp [[sampler(0)]]
) {
    float mask = video_rounded_mask(in.local_uv, in.half_size, in.params.x);
    float alpha = in.params.y * mask;
    float2 clamped = clamp(in.video_uv, float2(0.0), float2(1.0));
    float y = y_tex.sample(video_samp, clamped).r;
    float u = u_tex.sample(video_samp, clamped).r;
    float v = v_tex.sample(video_samp, clamped).r;
    if (video_uv_outside(in.video_uv)) {
        return float4(0.0, 0.0, 0.0, alpha);
    }
    float3 rgb = video_yuv_to_linear_rgb(y, u, v, in.params.z, in.params.w);
    return float4(rgb, alpha);
}

fragment float4 fs_video_rgba(
    VideoVarying in [[stage_in]],
    texture2d<float> rgba_tex [[texture(0)]],
    sampler video_samp [[sampler(0)]]
) {
    float mask = video_rounded_mask(in.local_uv, in.half_size, in.params.x);
    float alpha = in.params.y * mask;
    float2 clamped = clamp(in.video_uv, float2(0.0), float2(1.0));
    float4 sample = rgba_tex.sample(video_samp, clamped);
    if (video_uv_outside(in.video_uv)) {
        return float4(0.0, 0.0, 0.0, alpha);
    }
    return float4(sample.rgb, sample.a * alpha);
}
