#include <metal_stdlib>
using namespace metal;

struct RippleInstance {
    float4 rect_ndc [[attribute(0)]];
    float4 color [[attribute(1)]];
    float2 half_size [[attribute(2)]];
    float2 center_uv [[attribute(3)]];
    float2 params [[attribute(4)]]; // x = corner_radius, y = ripple_radius
};

struct Varying {
    float4 position [[position]];
    float2 local_uv;
    float4 color;
    float2 half_size;
    float2 center_uv;
    float2 params;
};

vertex Varying vs_ripple(RippleInstance inst [[stage_in]], uint vid [[vertex_id]]) {
    float2 t = float2((vid & 1) ? 1.0 : 0.0, (vid & 2) ? 1.0 : 0.0);
    Varying out;
    out.position = float4(mix(inst.rect_ndc.xy, inst.rect_ndc.zw, t), 0.0, 1.0);
    out.local_uv = t;
    out.color = inst.color;
    out.half_size = inst.half_size;
    out.center_uv = inst.center_uv;
    out.params = inst.params;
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
