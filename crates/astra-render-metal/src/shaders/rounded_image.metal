#include <metal_stdlib>
using namespace metal;

struct ImageInstance {
    float4 rect_ndc [[attribute(0)]];
    float4 tint [[attribute(1)]];
    float2 half_size [[attribute(2)]];
    float radius [[attribute(3)]];
};

struct Varying {
    float4 position [[position]];
    float2 uv;
    float2 local_uv;
    float4 tint;
    float2 half_size;
    float radius;
};

vertex Varying vs_image(ImageInstance inst [[stage_in]], uint vid [[vertex_id]]) {
    float2 t = float2((vid & 1) ? 1.0 : 0.0, (vid & 2) ? 1.0 : 0.0);
    Varying out;
    out.position = float4(mix(inst.rect_ndc.xy, inst.rect_ndc.zw, t), 0.0, 1.0);
    out.uv = t;
    out.local_uv = t;
    out.tint = inst.tint;
    out.half_size = inst.half_size;
    out.radius = inst.radius;
    return out;
}

fragment float4 fs_image(
    Varying in [[stage_in]],
    texture2d<float> img_tex [[texture(0)]],
    sampler img_samp [[sampler(0)]]
) {
    float4 sample = img_tex.sample(img_samp, in.uv) * in.tint;
    float2 p = (in.local_uv - 0.5) * 2.0 * in.half_size;
    float r = min(in.radius, min(in.half_size.x, in.half_size.y));
    float2 q = abs(p) - in.half_size + r;
    float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    float aa = max(fwidth(dist), 0.001);
    float alpha = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, dist);
    return float4(sample.rgb, sample.a * alpha);
}
