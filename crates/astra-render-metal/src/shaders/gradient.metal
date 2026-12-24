#include <metal_stdlib>
using namespace metal;

struct GradVertex {
    float2 pos [[attribute(0)]];
    float2 local_uv [[attribute(1)]];
    float4 start_color [[attribute(2)]];
    float4 end_color [[attribute(3)]];
    float2 half_size [[attribute(4)]];
    float2 params [[attribute(5)]]; // x = radius, y = angle_rad
};

struct Varying {
    float4 position [[position]];
    float2 local_uv;
    float4 start_color;
    float4 end_color;
    float2 half_size;
    float2 params;
};

vertex Varying vs_grad(GradVertex v [[stage_in]]) {
    Varying out;
    out.position = float4(v.pos, 0.0, 1.0);
    out.local_uv = v.local_uv;
    out.start_color = v.start_color;
    out.end_color = v.end_color;
    out.half_size = v.half_size;
    out.params = v.params;
    return out;
}

fragment float4 fs_grad(Varying in [[stage_in]]) {
    float2 dir = float2(cos(in.params.y), sin(in.params.y));
    float t = clamp(dot(in.local_uv - 0.5, dir) + 0.5, 0.0, 1.0);
    float4 color = mix(in.start_color, in.end_color, t);

    float2 p = (in.local_uv - 0.5) * 2.0 * in.half_size;
    float r = min(in.params.x, min(in.half_size.x, in.half_size.y));
    float2 q = abs(p) - in.half_size + r;
    float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    float alpha = 1.0 - smoothstep(-0.75, 0.75, dist);
    return float4(color.rgb, color.a * alpha);
}
