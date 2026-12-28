#include <metal_stdlib>
using namespace metal;

struct TextInstance {
    float4 rect_ndc [[attribute(0)]]; // x0, y0 (top-left), x1, y1 (bottom-right)
    float4 uv_rect [[attribute(1)]];  // u0, v0, u1, v1
    float4 color [[attribute(2)]];
    float4 rot_xform [[attribute(3)]]; // theta_rad, pivot_x_ndc, pivot_y_ndc, vw / vh
};

struct Varying {
    float4 position [[position]];
    float2 uv;
    float4 color;
};

vertex Varying vs_text(TextInstance inst [[stage_in]], uint vid [[vertex_id]]) {
    float2 t = float2((vid & 1) ? 1.0 : 0.0, (vid & 2) ? 1.0 : 0.0);
    float2 pos = mix(inst.rect_ndc.xy, inst.rect_ndc.zw, t);
    if (inst.rot_xform.x != 0.0) {
        float2 d = pos - inst.rot_xform.yz;
        float aspect = max(inst.rot_xform.w, 1e-4);
        float2 sq = float2(d.x * aspect, d.y);
        float c = cos(inst.rot_xform.x);
        float s = sin(inst.rot_xform.x);
        float2 r = float2(sq.x * c - sq.y * s, sq.x * s + sq.y * c);
        pos = inst.rot_xform.yz + float2(r.x / aspect, r.y);
    }
    Varying out;
    out.position = float4(pos, 0.0, 1.0);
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
    // Dual-polarity CoreText atlas: Light Mode (luma < 0.38) uses exact black-on-white coverage
    // (gamma = 1.0); Dark Mode (luma >= 0.38) uses exact white-on-black coverage with a minimal
    // trim so muted/syntax tokens stay crisp without thinning cyan, green, or secondary text.
    float luma = dot(in.color.rgb, float3(0.2126, 0.7152, 0.0722));
    float gamma = (luma >= 0.38) ? mix(1.06, 1.0, smoothstep(0.38, 0.78, luma)) : 1.0;
    float cov_corr = pow(cov, gamma);
    return float4(in.color.rgb, in.color.a * cov_corr);
}
