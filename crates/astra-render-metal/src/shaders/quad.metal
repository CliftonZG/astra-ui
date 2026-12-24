#include <metal_stdlib>
using namespace metal;

struct QuadVertex {
    float2 pos [[attribute(0)]];
    float2 local_uv [[attribute(1)]];
    float4 color [[attribute(2)]];
    float2 half_size [[attribute(3)]];
    float radius [[attribute(4)]];
};

struct Varying {
    float4 position [[position]];
    float2 local_uv;
    float4 color;
    float2 half_size;
    float radius;
};

vertex Varying vs_quad(QuadVertex v [[stage_in]]) {
    Varying out;
    out.position = float4(v.pos, 0.0, 1.0);
    out.local_uv = v.local_uv;
    out.color = v.color;
    out.half_size = v.half_size;
    out.radius = v.radius;
    return out;
}

fragment float4 fs_quad(Varying in [[stage_in]]) {
    float2 p = (in.local_uv - 0.5) * 2.0 * in.half_size;
    float r = min(in.radius, min(in.half_size.x, in.half_size.y));
    float2 q = abs(p) - in.half_size + r;
    float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    float alpha = 1.0 - smoothstep(-0.75, 0.75, dist);
    return float4(in.color.rgb, in.color.a * alpha);
}
