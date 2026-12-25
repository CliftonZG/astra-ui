#include <metal_stdlib>
using namespace metal;

struct RippleVertex {
    float2 pos [[attribute(0)]];
    float2 local_uv [[attribute(1)]];
    float4 color [[attribute(2)]];
    float2 half_size [[attribute(3)]];
    float2 center_uv [[attribute(4)]];
    float2 params [[attribute(5)]]; // x = corner_radius, y = ripple_radius
};

struct Varying {
    float4 position [[position]];
    float2 local_uv;
    float4 color;
    float2 half_size;
    float2 center_uv;
    float2 params;
};

vertex Varying vs_ripple(RippleVertex v [[stage_in]]) {
    Varying out;
    out.position = float4(v.pos, 0.0, 1.0);
    out.local_uv = v.local_uv;
    out.color = v.color;
    out.half_size = v.half_size;
    out.center_uv = v.center_uv;
    out.params = v.params;
    return out;
}

fragment float4 fs_ripple(Varying in [[stage_in]]) {
    float2 p = (in.local_uv - 0.5) * 2.0 * in.half_size;
    float r = min(in.params.x, min(in.half_size.x, in.half_size.y));
    float2 q = abs(p) - in.half_size + r;
    float box_dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    float box_mask = 1.0 - smoothstep(-0.75, 0.75, box_dist);

    float2 c = (in.center_uv - 0.5) * 2.0 * in.half_size;
    float radial = length(p - c) - in.params.y;
    float ripple_mask = 1.0 - smoothstep(-1.5, 1.5, radial);
    return float4(in.color.rgb, in.color.a * box_mask * ripple_mask);
}
