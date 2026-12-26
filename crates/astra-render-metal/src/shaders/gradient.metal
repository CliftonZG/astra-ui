#include <metal_stdlib>
using namespace metal;

struct GradInstance {
    float4 rect_ndc [[attribute(0)]]; // x0, y0 (top-left), x1, y1 (bottom-right)
    float4 start_color [[attribute(1)]];
    float4 end_color [[attribute(2)]];
    float2 half_size [[attribute(3)]];
    float2 params [[attribute(4)]]; // x = radius, y = angle_rad
};

struct Varying {
    float4 position [[position]];
    float2 local_uv;
    float4 start_color;
    float4 end_color;
    float2 half_size;
    float2 params;
};

vertex Varying vs_grad(GradInstance inst [[stage_in]], uint vid [[vertex_id]]) {
    float2 t = float2((vid & 1) ? 1.0 : 0.0, (vid & 2) ? 1.0 : 0.0);
    float2 pos = mix(inst.rect_ndc.xy, inst.rect_ndc.zw, t);
    Varying out;
    out.position = float4(pos, 0.0, 1.0);
    out.local_uv = t;
    out.start_color = inst.start_color;
    out.end_color = inst.end_color;
    out.half_size = inst.half_size;
    out.params = inst.params;
    return out;
}

fragment float4 fs_grad(Varying in [[stage_in]]) {
    float2 p = (in.local_uv - 0.5) * 2.0 * in.half_size;
    float r_raw = in.params.x;
    float t;
    if (r_raw < 0.0) {
        r_raw = -r_raw - 1.0;
        float gr = max(in.params.y, 1.0);
        float d = clamp(length(p) / gr, 0.0, 1.0);
        t = d * d * (3.0 - 2.0 * d);
    } else {
        float2 dir = float2(cos(in.params.y), sin(in.params.y));
        t = clamp(dot(in.local_uv - 0.5, dir) + 0.5, 0.0, 1.0);
    }
    float4 color = mix(in.start_color, in.end_color, t);

    float r = min(r_raw, min(in.half_size.x, in.half_size.y));
    float2 q = abs(p) - in.half_size + r;
    float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    float aa = max(fwidth(dist), 0.001);
    float alpha = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, dist);
    return float4(color.rgb, color.a * alpha);
}
