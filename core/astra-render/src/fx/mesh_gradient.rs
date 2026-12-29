//! Procedural bilinear 2×2 mesh-gradient evaluator for ambient backgrounds.

/// Evaluates a smooth 4-corner RGBA mesh gradient at normalized coordinates `(u, v)` in `[0, 1]`.
#[must_use]
pub fn sample_quad_mesh(
    tl: [f32; 4],
    tr: [f32; 4],
    bl: [f32; 4],
    br: [f32; 4],
    u: f32,
    v: f32,
) -> [f32; 4] {
    let su = smoothstep(u.clamp(0.0, 1.0));
    let sv = smoothstep(v.clamp(0.0, 1.0));
    let mut out = [0.0f32; 4];
    for i in 0..4 {
        let top = tl[i] + (tr[i] - tl[i]) * su;
        let bot = bl[i] + (br[i] - bl[i]) * su;
        out[i] = top + (bot - top) * sv;
    }
    out
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_match_exact_and_center_blends() {
        let tl = [1.0, 0.0, 0.0, 1.0];
        let tr = [0.0, 1.0, 0.0, 1.0];
        let bl = [0.0, 0.0, 1.0, 1.0];
        let br = [1.0, 1.0, 1.0, 1.0];
        assert_eq!(sample_quad_mesh(tl, tr, bl, br, 0.0, 0.0), tl);
        assert_eq!(sample_quad_mesh(tl, tr, bl, br, 1.0, 1.0), br);
        let mid = sample_quad_mesh(tl, tr, bl, br, 0.5, 0.5);
        assert!((mid[0] - 0.5).abs() < 1e-5);
        assert!((mid[1] - 0.5).abs() < 1e-5);
    }
}
