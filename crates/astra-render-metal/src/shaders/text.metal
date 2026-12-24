#include <metal_stdlib>
using namespace metal;

struct TextVertex {
    float2 pos [[attribute(0)]];
    float2 uv [[attribute(1)]];
    float4 color [[attribute(2)]];
};

struct Varying {
    float4 position [[position]];
    float2 uv;
    float4 color;
};

vertex Varying vs_text(TextVertex v [[stage_in]]) {
    Varying out;
    out.position = float4(v.pos, 0.0, 1.0);
    out.uv = v.uv;
    out.color = v.color;
    return out;
}

fragment float4 fs_text(
    Varying in [[stage_in]],
    texture2d<float> atlas [[texture(0)]],
    sampler samp [[sampler(0)]]
) {
    float cov = atlas.sample(samp, in.uv).r;
    return float4(in.color.rgb, in.color.a * cov);
}
