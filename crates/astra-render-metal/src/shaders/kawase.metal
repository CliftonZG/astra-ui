#include <metal_stdlib>
using namespace metal;

struct KawaseOut {
    float4 pos [[position]];
    float2 uv;
};

vertex KawaseOut vs_kawase(uint vid [[vertex_id]]) {
    constexpr float2 positions[3] = {
        float2(-1.0, -1.0),
        float2( 3.0, -1.0),
        float2(-1.0,  3.0),
    };
    float2 p = positions[vid];
    KawaseOut out;
    out.pos = float4(p, 0.0, 1.0);
    out.uv = float2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fragment float4 fs_down(
    KawaseOut in [[stage_in]],
    texture2d<float> src_tex [[texture(0)]],
    sampler src_samp [[sampler(0)]],
    constant float4& texel_offset [[buffer(0)]]
) {
    float2 o = texel_offset.xy;
    float4 sum = src_tex.sample(src_samp, in.uv) * 4.0;
    sum += src_tex.sample(src_samp, in.uv + float2(-o.x, -o.y));
    sum += src_tex.sample(src_samp, in.uv + float2( o.x, -o.y));
    sum += src_tex.sample(src_samp, in.uv + float2(-o.x,  o.y));
    sum += src_tex.sample(src_samp, in.uv + float2( o.x,  o.y));
    return sum / 8.0;
}

fragment float4 fs_up(
    KawaseOut in [[stage_in]],
    texture2d<float> src_tex [[texture(0)]],
    sampler src_samp [[sampler(0)]],
    constant float4& texel_offset [[buffer(0)]]
) {
    float2 o = texel_offset.xy;
    float4 sum = src_tex.sample(src_samp, in.uv + float2(-o.x * 2.0, 0.0));
    sum += src_tex.sample(src_samp, in.uv + float2(-o.x,  o.y)) * 2.0;
    sum += src_tex.sample(src_samp, in.uv + float2( 0.0,  o.y * 2.0));
    sum += src_tex.sample(src_samp, in.uv + float2( o.x,  o.y)) * 2.0;
    sum += src_tex.sample(src_samp, in.uv + float2( o.x * 2.0, 0.0));
    sum += src_tex.sample(src_samp, in.uv + float2( o.x, -o.y)) * 2.0;
    sum += src_tex.sample(src_samp, in.uv + float2( 0.0, -o.y * 2.0));
    sum += src_tex.sample(src_samp, in.uv + float2(-o.x, -o.y)) * 2.0;
    return sum / 12.0;
}

fragment float4 fs_blit(
    KawaseOut in [[stage_in]],
    texture2d<float> src_tex [[texture(0)]],
    sampler src_samp [[sampler(0)]],
    constant float4& uv_scale [[buffer(0)]]
) {
    return src_tex.sample(src_samp, in.uv * uv_scale.xy);
}
