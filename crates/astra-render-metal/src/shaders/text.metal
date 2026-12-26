#include <metal_stdlib>
using namespace metal;

struct TextInstance {
    float4 rect_ndc [[attribute(0)]]; // x0, y0 (top-left), x1, y1 (bottom-right)
    float4 uv_rect [[attribute(1)]];  // u0, v0, u1, v1
    float4 color [[attribute(2)]];
};

struct Varying {
    float4 position [[position]];
    float2 uv;
    float4 color;
};

vertex Varying vs_text(TextInstance inst [[stage_in]], uint vid [[vertex_id]]) {
    float2 t = float2((vid & 1) ? 1.0 : 0.0, (vid & 2) ? 1.0 : 0.0);
    Varying out;
    out.position = float4(mix(inst.rect_ndc.xy, inst.rect_ndc.zw, t), 0.0, 1.0);
    out.uv = mix(inst.uv_rect.xy, inst.uv_rect.zw, t);
    out.color = inst.color;
    return out;
}

fragment float4 fs_text(
    Varying in [[stage_in]],
    texture2d<float> atlas [[texture(0)]],
    sampler samp [[sampler(0)]]
) {
    float cov = clamp(atlas.sample(samp, in.uv).r, 0.0, 1.0);
    // CoreText-style stem darkening tuned for BGRA8Unorm sRGB values:
    // uses peak-channel brightness so saturated syntax colors (blue/red/green)
    // get the same stroke weight lift as white text on dark themes, while dark
    // ink on light themes stays crisp.
    float v = max(in.color.r, max(in.color.g, in.color.b));
    float gamma = mix(1.04, 0.82, smoothstep(0.25, 0.60, v));
    float cov_corr = pow(cov, gamma);
    return float4(in.color.rgb, in.color.a * cov_corr);
}
