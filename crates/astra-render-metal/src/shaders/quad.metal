#include <metal_stdlib>
using namespace metal;

struct QuadInstance {
    float2 center_ndc [[attribute(0)]];
    float2 axis_x_ndc [[attribute(1)]];
    float2 axis_y_ndc [[attribute(2)]];
    float2 uv_pad [[attribute(3)]];
    float4 color [[attribute(4)]];
    float2 half_size [[attribute(5)]];
    float radius [[attribute(6)]];
    float border_width [[attribute(7)]];
};

struct Varying {
    float4 position [[position]];
    float2 local_uv;
    float4 color;
    float2 half_size;
    float radius;
    float border_width;
};

vertex Varying vs_quad(QuadInstance inst [[stage_in]], uint vid [[vertex_id]]) {
    float2 corner = float2((vid & 1) ? 1.0 : -1.0, (vid & 2) ? 1.0 : -1.0);
    Varying out;
    out.position = float4(inst.center_ndc + inst.axis_x_ndc * corner.x + inst.axis_y_ndc * corner.y, 0.0, 1.0);
    out.local_uv = float2(0.5, 0.5) + corner * inst.uv_pad;
    out.color = inst.color;
    out.half_size = inst.half_size;
    out.radius = inst.radius;
    out.border_width = inst.border_width;
    return out;
}

fragment float4 fs_quad(Varying in [[stage_in]]) {
    float2 p = (in.local_uv - 0.5) * 2.0 * in.half_size;
    if (in.border_width < 0.0) {
        // Analytic Gaussian rounded-box drop shadow: sigma = -border_width, quad padded by 3*sigma.
        float sigma = max(-in.border_width, 0.5);
        float pad = sigma * 3.0;
        float2 box_hs = max(in.half_size - pad, 0.0);
        float r_box = clamp(in.radius - pad, 0.0, min(box_hs.x, box_hs.y));
        float2 q_s = abs(p) - box_hs + r_box;
        float d_s = length(max(q_s, 0.0)) + min(max(q_s.x, q_s.y), 0.0) - r_box;
        float t = max(d_s, 0.0) / sigma;
        float falloff = exp(-0.5 * t * t);
        return float4(in.color.rgb, in.color.a * falloff);
    }
    float r = min(in.radius, min(in.half_size.x, in.half_size.y));
    float2 q = abs(p) - in.half_size + r;
    float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    float aa = max(fwidth(dist), 0.001);
    float outer = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, dist);
    if (in.border_width > 0.0) {
        float inner = 1.0 - smoothstep(-aa * 0.5, aa * 0.5, dist + in.border_width);
        return float4(in.color.rgb, in.color.a * max(outer - inner, 0.0));
    }
    return float4(in.color.rgb, in.color.a * outer);
}
