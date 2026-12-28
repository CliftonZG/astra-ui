// GPU video presentation shader supporting Tier 2 planar YUV (NV12, I420)
// and Tier 1 external/RGBA8 GPU textures with BT.709 / BT.601 color conversion,
// VideoFit UV letterbox/cover/fill mapping, rounded-rect SDF clipping, and opacity.

@group(0) @binding(0)
var plane_y_or_rgba: texture_2d<f32>;

@group(0) @binding(1)
var plane_u_or_uv: texture_2d<f32>;

@group(0) @binding(2)
var plane_v: texture_2d<f32>;

@group(0) @binding(3)
var video_samp: sampler;

struct VideoVertexInput {
    @location(0) position: vec2<f32>,
    @location(1) local_uv: vec2<f32>,
    @location(2) video_uv: vec2<f32>,
    @location(3) rect_half_size: vec2<f32>,
    // (radius, opacity, color_space: 0=BT.709 1=BT.601, range: 0=Limited 1=Full)
    @location(4) params: vec4<f32>,
}

struct VideoVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
    @location(1) video_uv: vec2<f32>,
    @location(2) rect_half_size: vec2<f32>,
    @location(3) params: vec4<f32>,
}

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn rounded_mask(local_uv: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let local = (local_uv * 2.0 - vec2<f32>(1.0, 1.0)) * half_size;
    let r = clamp(radius, 0.0, min(half_size.x, half_size.y));
    let d = sd_rounded_box(local, half_size, r);
    return 1.0 - smoothstep(-0.6, 0.6, d);
}

fn srgb_channel_to_linear(c: f32) -> f32 {
    let v = clamp(c, 0.0, 1.0);
    if v <= 0.04045 {
        return v / 12.92;
    }
    return pow((v + 0.055) / 1.055, 2.4);
}

fn srgb_to_linear(rgb: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        srgb_channel_to_linear(rgb.r),
        srgb_channel_to_linear(rgb.g),
        srgb_channel_to_linear(rgb.b),
    );
}

fn yuv_to_linear_rgb(y_raw: f32, u_raw: f32, v_raw: f32, color_space: f32, range_mode: f32) -> vec3<f32> {
    let is_full = range_mode > 0.5;
    let is_bt601 = color_space > 0.5;

    var y = y_raw;
    var cb = u_raw - 0.5;
    var cr = v_raw - 0.5;

    if !is_full {
        // Limited/studio range: Y in [16/255, 235/255], Cb/Cr in [16/255, 240/255].
        y = max(0.0, (y_raw - 0.0627451) * 1.16438356);
        cb = (u_raw - 0.5019608) * 1.13839286;
        cr = (v_raw - 0.5019608) * 1.13839286;
    }

    var srgb: vec3<f32>;
    if is_bt601 {
        // ITU-R BT.601 matrix
        srgb = vec3<f32>(
            y + 1.402 * cr,
            y - 0.344136 * cb - 0.714136 * cr,
            y + 1.772 * cb,
        );
    } else {
        // ITU-R BT.709 matrix (HD/UHD default)
        srgb = vec3<f32>(
            y + 1.5748 * cr,
            y - 0.187324 * cb - 0.468124 * cr,
            y + 1.8556 * cb,
        );
    }
    return srgb_to_linear(srgb);
}

fn is_outside_video_uv(uv: vec2<f32>) -> bool {
    return uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0;
}

@vertex
fn vs_main(in: VideoVertexInput) -> VideoVertexOutput {
    var out: VideoVertexOutput;
    out.clip_position = vec4<f32>(in.position, 0.0, 1.0);
    out.local_uv = in.local_uv;
    out.video_uv = in.video_uv;
    out.rect_half_size = in.rect_half_size;
    out.params = in.params;
    return out;
}

@fragment
fn fs_nv12(in: VideoVertexOutput) -> @location(0) vec4<f32> {
    let mask = rounded_mask(in.local_uv, in.rect_half_size, in.params.x);
    let alpha = in.params.y * mask;
    let clamped_uv = clamp(in.video_uv, vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0));
    let y = textureSample(plane_y_or_rgba, video_samp, clamped_uv).r;
    let uv = textureSample(plane_u_or_uv, video_samp, clamped_uv).rg;
    if is_outside_video_uv(in.video_uv) {
        return vec4<f32>(0.0, 0.0, 0.0, alpha);
    }
    let rgb = yuv_to_linear_rgb(y, uv.x, uv.y, in.params.z, in.params.w);
    return vec4<f32>(rgb, alpha);
}

@fragment
fn fs_i420(in: VideoVertexOutput) -> @location(0) vec4<f32> {
    let mask = rounded_mask(in.local_uv, in.rect_half_size, in.params.x);
    let alpha = in.params.y * mask;
    let clamped_uv = clamp(in.video_uv, vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0));
    let y = textureSample(plane_y_or_rgba, video_samp, clamped_uv).r;
    let u = textureSample(plane_u_or_uv, video_samp, clamped_uv).r;
    let v = textureSample(plane_v, video_samp, clamped_uv).r;
    if is_outside_video_uv(in.video_uv) {
        return vec4<f32>(0.0, 0.0, 0.0, alpha);
    }
    let rgb = yuv_to_linear_rgb(y, u, v, in.params.z, in.params.w);
    return vec4<f32>(rgb, alpha);
}

@fragment
fn fs_rgba(in: VideoVertexOutput) -> @location(0) vec4<f32> {
    let mask = rounded_mask(in.local_uv, in.rect_half_size, in.params.x);
    let alpha = in.params.y * mask;
    let clamped_uv = clamp(in.video_uv, vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0));
    let texel = textureSample(plane_y_or_rgba, video_samp, clamped_uv);
    if is_outside_video_uv(in.video_uv) {
        return vec4<f32>(0.0, 0.0, 0.0, alpha);
    }
    return vec4<f32>(texel.rgb, texel.a * alpha);
}
