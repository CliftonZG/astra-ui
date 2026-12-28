//! Excalidraw / Rough.js-inspired deterministic hand-drawn vector geometry.
//!
//! Generates organic double-stroke sketchy lines, bowed rectangles, diamonds,
//! ellipses, arrowheads, and hachure / cross-hatch fills directly as
//! [`VectorPath`]s. Setting `roughness = 0.0` produces crisp geometric shapes
//! (Apple Freeform / Miro style) through the exact same API.

use astra_render::VectorPath;
use std::f32::consts::TAU;

/// Fill pattern applied to closed whiteboard shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FillStyle {
    #[default]
    Solid,
    Hachure,
    CrossHatch,
    None,
}

/// Visual stroke and sketchiness parameters for a whiteboard element.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoughStyle {
    /// Deterministic PRNG seed so hand-drawn jitter never shimmers across frames.
    pub seed: u64,
    /// `0.0` = crisp geometric (Freeform), `1.0` = classic Excalidraw sketch, `2.0+` = loose.
    pub roughness: f32,
    /// Midpoint bowing amplitude in pixels per unit roughness.
    pub bowing: f32,
    /// Spacing between hachure fill strokes in world units.
    pub hachure_gap: f32,
    /// Angle of hachure lines in degrees.
    pub hachure_angle_deg: f32,
    pub fill_style: FillStyle,
}

impl Default for RoughStyle {
    fn default() -> Self {
        Self {
            seed: 1,
            roughness: 1.0,
            bowing: 1.0,
            hachure_gap: 8.0,
            hachure_angle_deg: -41.0,
            fill_style: FillStyle::Hachure,
        }
    }
}

impl RoughStyle {
    /// Crisp geometric preset (Apple Freeform / Miro style).
    #[must_use]
    pub fn crisp() -> Self {
        Self {
            seed: 1,
            roughness: 0.0,
            bowing: 0.0,
            hachure_gap: 8.0,
            hachure_angle_deg: -41.0,
            fill_style: FillStyle::Solid,
        }
    }

    /// Classic Excalidraw hand-drawn preset with deterministic seed.
    #[must_use]
    pub fn sketchy(seed: u64) -> Self {
        Self {
            seed: seed.max(1),
            ..Self::default()
        }
    }
}

/// Fast deterministic SplitMix64 PRNG so sketches are 100% stable across frames.
#[derive(Debug, Clone, Copy)]
struct SketchRng(u64);

impl SketchRng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a deterministic float in `[-1.0, 1.0]`.
    fn signed(&mut self) -> f32 {
        let unit = ((self.next_u64() >> 40) as f32) / ((1_u32 << 24) as f32);
        unit * 2.0 - 1.0
    }
}

/// Appends one hand-drawn (or crisp) line segment into `path`.
pub fn append_rough_line(
    path: &mut VectorPath,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    style: RoughStyle,
) {
    let mut rng = SketchRng::new(style.seed);
    append_line_with_rng(path, x0, y0, x1, y1, style, &mut rng);
}

fn append_line_with_rng(
    path: &mut VectorPath,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    style: RoughStyle,
    rng: &mut SketchRng,
) {
    let rough = style.roughness.max(0.0);
    if rough <= 1e-4 {
        path.move_to(x0, y0).line_to(x1, y1);
        return;
    }

    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let max_offset = (rough * 2.2).min(len * 0.08);
    let bow = style.bowing * rough * (len / 200.0).min(1.5) * 2.4;

    // Double-stroke pass for authentic pen/marker sketch feel
    for pass in 0..2 {
        let scale = if pass == 0 { 1.0 } else { 0.65 };
        let sx = x0 + rng.signed() * max_offset * scale;
        let sy = y0 + rng.signed() * max_offset * scale;
        let ex = x1 + rng.signed() * max_offset * scale;
        let ey = y1 + rng.signed() * max_offset * scale;

        let nx = -dy / len;
        let ny = dx / len;
        let mid_t = 0.5 + rng.signed() * 0.08;
        let bend = rng.signed() * bow * scale;
        let cx = sx + (ex - sx) * mid_t + nx * bend;
        let cy = sy + (ey - sy) * mid_t + ny * bend;

        path.move_to(sx, sy).quad_to(cx, cy, ex, ey);
    }
}

/// Generates a crisp or sketchy rectangle stroke [`VectorPath`].
#[must_use]
pub fn rough_rect_stroke(x: f32, y: f32, w: f32, h: f32, style: RoughStyle) -> VectorPath {
    let mut path = VectorPath::new();
    let mut rng = SketchRng::new(style.seed);
    let pts = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    for i in 0..4 {
        let a = pts[i];
        let b = pts[(i + 1) % 4];
        append_line_with_rng(&mut path, a.0, a.1, b.0, b.1, style, &mut rng);
    }
    path
}

/// Generates a solid fill [`VectorPath`] for a rectangle.
#[must_use]
pub fn solid_rect_path(x: f32, y: f32, w: f32, h: f32) -> VectorPath {
    let mut p = VectorPath::new();
    p.move_to(x, y)
        .line_to(x + w, y)
        .line_to(x + w, y + h)
        .line_to(x, y + h)
        .close();
    p
}

/// Generates a crisp or sketchy diamond stroke [`VectorPath`].
#[must_use]
pub fn rough_diamond_stroke(x: f32, y: f32, w: f32, h: f32, style: RoughStyle) -> VectorPath {
    let mut path = VectorPath::new();
    let mut rng = SketchRng::new(style.seed);
    let pts = [
        (x + w * 0.5, y),
        (x + w, y + h * 0.5),
        (x + w * 0.5, y + h),
        (x, y + h * 0.5),
    ];
    for i in 0..4 {
        let a = pts[i];
        let b = pts[(i + 1) % 4];
        append_line_with_rng(&mut path, a.0, a.1, b.0, b.1, style, &mut rng);
    }
    path
}

/// Generates a solid fill [`VectorPath`] for a diamond.
#[must_use]
pub fn solid_diamond_path(x: f32, y: f32, w: f32, h: f32) -> VectorPath {
    let mut p = VectorPath::new();
    p.move_to(x + w * 0.5, y)
        .line_to(x + w, y + h * 0.5)
        .line_to(x + w * 0.5, y + h)
        .line_to(x, y + h * 0.5)
        .close();
    p
}

/// Generates a crisp or sketchy ellipse stroke [`VectorPath`].
#[must_use]
pub fn rough_ellipse_stroke(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    style: RoughStyle,
) -> VectorPath {
    let mut path = VectorPath::new();
    let rough = style.roughness.max(0.0);
    let steps = 28_usize;
    let passes = if rough > 1e-4 { 2 } else { 1 };
    let mut rng = SketchRng::new(style.seed);

    for pass in 0..passes {
        let jitter = rough * (if pass == 0 { 1.4 } else { 1.0 });
        let overlap = if rough > 1e-4 { 2 } else { 0 };
        for i in 0..=(steps + overlap) {
            let a = (i as f32 / steps as f32) * TAU;
            let px = cx + rx * a.cos() + rng.signed() * jitter;
            let py = cy + ry * a.sin() + rng.signed() * jitter;
            if i == 0 {
                path.move_to(px, py);
            } else {
                path.line_to(px, py);
            }
        }
        if rough <= 1e-4 {
            path.close();
        }
    }
    path
}

/// Generates a solid fill [`VectorPath`] for an ellipse.
#[must_use]
pub fn solid_ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> VectorPath {
    let mut p = VectorPath::new();
    let steps = 28_usize;
    for i in 0..steps {
        let a = (i as f32 / steps as f32) * TAU;
        let px = cx + rx * a.cos();
        let py = cy + ry * a.sin();
        if i == 0 {
            p.move_to(px, py);
        } else {
            p.line_to(px, py);
        }
    }
    p.close();
    p
}

/// Generates diagonal hachure or cross-hatch fill strokes clipped to a rectangle.
#[must_use]
pub fn rough_hachure_rect(x: f32, y: f32, w: f32, h: f32, style: RoughStyle) -> VectorPath {
    let mut path = VectorPath::new();
    if w <= 1.0 || h <= 1.0 {
        return path;
    }
    let gap = style.hachure_gap.max(3.0);
    let mut rng = SketchRng::new(style.seed ^ 0xA5A5_5A5A);

    let angles: &[f32] = match style.fill_style {
        FillStyle::Hachure => &[style.hachure_angle_deg],
        FillStyle::CrossHatch => &[style.hachure_angle_deg, style.hachure_angle_deg + 90.0],
        FillStyle::Solid | FillStyle::None => return path,
    };

    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let diag = (w * w + h * h).sqrt();

    for &angle_deg in angles {
        let rad = angle_deg.to_radians();
        let (sin_a, cos_a) = rad.sin_cos();
        let nx = -sin_a;
        let ny = cos_a;

        let mut offset = -diag * 0.5;
        while offset <= diag * 0.5 {
            let px = cx + nx * offset;
            let py = cy + ny * offset;
            let x0 = px - cos_a * diag;
            let y0 = py - sin_a * diag;
            let x1 = px + cos_a * diag;
            let y1 = py + sin_a * diag;

            if let Some((cx0, cy0, cx1, cy1)) = clip_segment_to_rect((x0, y0), (x1, y1), [x, y, x + w, y + h])
            {
                let jitter = style.roughness.max(0.0) * 0.8;
                path.move_to(cx0 + rng.signed() * jitter, cy0 + rng.signed() * jitter)
                    .line_to(cx1 + rng.signed() * jitter, cy1 + rng.signed() * jitter);
            }
            offset += gap;
        }
    }
    path
}

/// Liang-Barsky segment clipping against `[xmin, xmax] × [ymin, ymax]`.
fn clip_segment_to_rect(
    (x0, y0): (f32, f32),
    (x1, y1): (f32, f32),
    [xmin, ymin, xmax, ymax]: [f32; 4],
) -> Option<(f32, f32, f32, f32)> {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;

    for (p, q) in [
        (-dx, x0 - xmin),
        (dx, xmax - x0),
        (-dy, y0 - ymin),
        (dy, ymax - y0),
    ] {
        if p.abs() <= 1e-6 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }

    if t0 <= t1 {
        Some((x0 + t0 * dx, y0 + t0 * dy, x0 + t1 * dx, y0 + t1 * dy))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rough_rect_is_deterministic_for_same_seed_and_varies_across_seeds() {
        let a = rough_rect_stroke(0.0, 0.0, 120.0, 80.0, RoughStyle::sketchy(42));
        let b = rough_rect_stroke(0.0, 0.0, 120.0, 80.0, RoughStyle::sketchy(42));
        let c = rough_rect_stroke(0.0, 0.0, 120.0, 80.0, RoughStyle::sketchy(99));
        assert_eq!(a, b);
        assert_ne!(a, c);
        // 4 edges * 2 sketch passes * 2 cmds (MoveTo + QuadTo) = 16 commands
        assert_eq!(a.commands.len(), 16);
    }

    #[test]
    fn hachure_and_cross_hatch_produce_clipped_fill_lines() {
        let hach = rough_hachure_rect(10.0, 10.0, 80.0, 60.0, RoughStyle::sketchy(7));
        let mut cross_style = RoughStyle::sketchy(7);
        cross_style.fill_style = FillStyle::CrossHatch;
        let cross = rough_hachure_rect(10.0, 10.0, 80.0, 60.0, cross_style);

        assert!(!hach.commands.is_empty());
        assert!(cross.commands.len() > hach.commands.len());
    }
}
