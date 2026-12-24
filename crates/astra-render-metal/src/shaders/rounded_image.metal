#include <metal_stdlib>
using namespace metal;

struct ImageVertex {
    float2 pos [[attribute(0)]];
    float2 uv [[attribute(1)]];
    float2 local_uv [[attribute(2)]];
    float4 tint [[attribute(3)]];
    float2 half_size [[attribute(4)]];
    float radius [[attribute(5)]];
};

struct Varying {
    float4 position [[position]];
    float2 uv;
    float2 local_uv;
    float4 tint;
    float2 half_size;
    float radius;
};

vertex Varying vs_image(ImageVertex v [[stage_in]]) {
    Varying out;
    out.position = float4(v.pos, 0.0, 1.0);
    out.uv = v.uv;
    out.local_uv = v.local_uv;
    out.tint = v.tint;
    out.half_size = v.half_size;
    out.radius = v.radius;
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
    float alpha = 1.0 - smoothstep(-0.75, 0.75, dist);
    return float4(sample.rgb, sample.a * alpha);
}
