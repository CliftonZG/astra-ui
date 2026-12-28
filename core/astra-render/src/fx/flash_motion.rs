//! Flash-inspired vector morphing ([`ShapeTween`]) and constant-speed path
//! animation ([`MotionGuide`]) built directly on [`VectorPath`].

use super::surface_fx::VectorPath;
use serde::{Deserialize, Serialize};

/// Extracts an ordered vertex polyline from a [`VectorPath`] by flattening curves.
#[must_use]
pub fn extract_polyline(path: &VectorPath, curve_steps: usize) -> Vec<(f32, f32)> {
    let segs = path.flatten(curve_steps.max(2));
    if segs.is_empty() {
        return Vec::new();
    }
    let mut pts = Vec::with_capacity(segs.len() + 1);
    for (idx, (a, b)) in segs.into_iter().enumerate() {
        if idx == 0 {
            pts.push(a);
        } else if let Some(&last) = pts.last() {
            let d2 = (a.0 - last.0).powi(2) + (a.1 - last.1).powi(2);
            if d2 > 1e-6 {
                pts.push(a);
            }
        }
        if let Some(&last) = pts.last() {
            let d2 = (b.0 - last.0).powi(2) + (b.1 - last.1).powi(2);
            if d2 > 1e-6 {
                pts.push(b);
            }
        }
    }
    pts
}

/// Resamples a polyline to `sample_count` vertices spaced uniformly by arc length.
#[must_use]
pub fn resample_polyline(pts: &[(f32, f32)], sample_count: usize, closed: bool) -> Vec<(f32, f32)> {
    let n = sample_count.max(2);
    if pts.is_empty() {
        return vec![(0.0, 0.0); n];
    }
    if pts.len() == 1 {
        return vec![pts[0]; n];
    }

    let mut chain = pts.to_vec();
    if closed {
        let first = chain[0];
        let last = *chain.last().unwrap_or(&first);
        let d2 = (first.0 - last.0).powi(2) + (first.1 - last.1).powi(2);
        if d2 > 1e-6 {
            chain.push(first);
        }
    }

    let mut cum = Vec::with_capacity(chain.len());
    cum.push(0.0_f32);
    for w in chain.windows(2) {
        let dx = w[1].0 - w[0].0;
        let dy = w[1].1 - w[0].1;
        let prev = *cum.last().unwrap_or(&0.0);
        cum.push(prev + (dx * dx + dy * dy).sqrt());
    }

    let total = *cum.last().unwrap_or(&0.0);
    if total <= 1e-6 {
        return vec![chain[0]; n];
    }

    let denom = if closed { n as f32 } else { (n - 1) as f32 };
    let mut out = Vec::with_capacity(n);
    let mut seg_idx = 0_usize;

    for i in 0..n {
        let target = (i as f32 / denom) * total;
        while seg_idx + 1 < cum.len() - 1 && cum[seg_idx + 1] < target {
            seg_idx += 1;
        }
        let d0 = cum[seg_idx];
        let d1 = cum[seg_idx + 1];
        let span = (d1 - d0).max(f32::EPSILON);
        let frac = ((target - d0) / span).clamp(0.0, 1.0);
        let p0 = chain[seg_idx];
        let p1 = chain[seg_idx + 1];
        out.push((p0.0 + (p1.0 - p0.0) * frac, p0.1 + (p1.1 - p0.1) * frac));
    }

    out
}

/// Aligns a closed target contour against `src` by choosing the cyclic shift and
/// winding direction that minimizes total squared vertex travel distance.
fn align_closed_contour(src: &[(f32, f32)], dst: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let n = src.len();
    if n == 0 || dst.len() != n {
        return dst.to_vec();
    }

    let mut best_cost = f32::INFINITY;
    let mut best_shift = 0_usize;
    let mut best_rev = false;

    for rev in [false, true] {
        for shift in 0..n {
            let mut cost = 0.0_f32;
            for (i, &a) in src.iter().enumerate() {
                let j = if rev {
                    (n + shift - (i % n)) % n
                } else {
                    (shift + i) % n
                };
                let b = dst[j];
                let dx = b.0 - a.0;
                let dy = b.1 - a.1;
                cost += dx * dx + dy * dy;
            }
            if cost < best_cost {
                best_cost = cost;
                best_shift = shift;
                best_rev = rev;
            }
        }
    }

    let mut aligned = Vec::with_capacity(n);
    for i in 0..n {
        let j = if best_rev {
            (n + best_shift - (i % n)) % n
        } else {
            (best_shift + i) % n
        };
        aligned.push(dst[j]);
    }
    aligned
}

/// Smooth vector shape morph between two [`VectorPath`]s of arbitrary topology.
///
/// Resamples both paths to a common vertex count and (for closed contours)
/// aligns cyclic winding so the morph avoids unnecessary twist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShapeTween {
    from: Vec<(f32, f32)>,
    to: Vec<(f32, f32)>,
    closed: bool,
}

impl ShapeTween {
    /// Builds a [`ShapeTween`] morphing `start` into `end` using `sample_count` resampled vertices.
    #[must_use]
    pub fn from_paths(
        start: &VectorPath,
        end: &VectorPath,
        sample_count: usize,
        closed: bool,
    ) -> Self {
        let n = sample_count.max(3);
        let raw_a = extract_polyline(start, 16);
        let raw_b = extract_polyline(end, 16);
        let from = resample_polyline(&raw_a, n, closed);
        let resampled_b = resample_polyline(&raw_b, n, closed);
        let to = if closed {
            align_closed_contour(&from, &resampled_b)
        } else {
            resampled_b
        };
        Self { from, to, closed }
    }

    /// Returns the morphed vertices at progress `t` in `[0.0, 1.0]`.
    #[must_use]
    pub fn morph_points(&self, t: f32) -> Vec<(f32, f32)> {
        let u = t.clamp(0.0, 1.0);
        self.from
            .iter()
            .zip(self.to.iter())
            .map(|(&(ax, ay), &(bx, by))| (ax + (bx - ax) * u, ay + (by - ay) * u))
            .collect()
    }

    /// Builds a renderable [`VectorPath`] at progress `t` in `[0.0, 1.0]`.
    #[must_use]
    pub fn morph(&self, t: f32) -> VectorPath {
        let pts = self.morph_points(t);
        let mut path = VectorPath::new();
        for (i, &(x, y)) in pts.iter().enumerate() {
            if i == 0 {
                path.move_to(x, y);
            } else {
                path.line_to(x, y);
            }
        }
        if self.closed && pts.len() >= 3 {
            path.close();
        }
        path
    }

    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.from.len()
    }

    #[must_use]
    pub const fn is_closed(&self) -> bool {
        self.closed
    }
}

/// Position and tangent heading sampled along a [`MotionGuide`].
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct MotionPose {
    pub x: f32,
    pub y: f32,
    /// Tangent angle in radians (`atan2(dy, dx)`), for Flash-style "Orient to path".
    pub angle_rad: f32,
}

impl MotionPose {
    /// Tangent angle converted to degrees.
    #[must_use]
    pub fn angle_deg(self) -> f32 {
        self.angle_rad.to_degrees()
    }
}

/// Constant-speed arc-length parameterized path guide with tangent orientation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionGuide {
    points: Vec<(f32, f32)>,
    cumulative_lengths: Vec<f32>,
}

impl MotionGuide {
    /// Builds a [`MotionGuide`] from any [`VectorPath`] (lines, quads, cubics).
    #[must_use]
    pub fn from_path(path: &VectorPath, curve_steps: usize) -> Self {
        let points = extract_polyline(path, curve_steps.max(4));
        let mut cumulative_lengths = Vec::with_capacity(points.len());
        if !points.is_empty() {
            cumulative_lengths.push(0.0);
            for w in points.windows(2) {
                let dx = w[1].0 - w[0].0;
                let dy = w[1].1 - w[0].1;
                let prev = *cumulative_lengths.last().unwrap_or(&0.0);
                cumulative_lengths.push(prev + (dx * dx + dy * dy).sqrt());
            }
        }
        Self {
            points,
            cumulative_lengths,
        }
    }

    /// Total arc length of the guide path.
    #[must_use]
    pub fn total_length(&self) -> f32 {
        self.cumulative_lengths.last().copied().unwrap_or(0.0)
    }

    /// Samples position and tangent heading at normalized progress `t` in `[0.0, 1.0]`.
    #[must_use]
    pub fn sample(&self, t: f32) -> MotionPose {
        if self.points.is_empty() {
            return MotionPose::default();
        }
        if self.points.len() == 1 {
            let (x, y) = self.points[0];
            return MotionPose {
                x,
                y,
                angle_rad: 0.0,
            };
        }

        let total = self.total_length();
        if total <= 1e-6 {
            let (x, y) = self.points[0];
            return MotionPose {
                x,
                y,
                angle_rad: 0.0,
            };
        }

        let target = t.clamp(0.0, 1.0) * total;
        let idx = match self
            .cumulative_lengths
            .binary_search_by(|v| v.total_cmp(&target))
        {
            Ok(i) => i.min(self.points.len() - 2),
            Err(i) => i.saturating_sub(1).min(self.points.len() - 2),
        };

        let d0 = self.cumulative_lengths[idx];
        let d1 = self.cumulative_lengths[idx + 1];
        let span = (d1 - d0).max(f32::EPSILON);
        let frac = ((target - d0) / span).clamp(0.0, 1.0);
        let p0 = self.points[idx];
        let p1 = self.points[idx + 1];
        let dx = p1.0 - p0.0;
        let dy = p1.1 - p0.1;

        MotionPose {
            x: p0.0 + dx * frac,
            y: p0.1 + dy * frac,
            angle_rad: dy.atan2(dx),
        }
    }

    /// Uniformly samples `count` points along the guide for debug or preview rendering.
    #[must_use]
    pub fn sample_points(&self, count: usize) -> Vec<(f32, f32)> {
        let n = count.max(2);
        (0..n)
            .map(|i| {
                let p = self.sample(i as f32 / (n - 1) as f32);
                (p.x, p.y)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square_path(size: f32) -> VectorPath {
        let mut p = VectorPath::new();
        p.move_to(0.0, 0.0)
            .line_to(size, 0.0)
            .line_to(size, size)
            .line_to(0.0, size)
            .close();
        p
    }

    #[test]
    fn shape_tween_aligns_reversed_contour_without_twist() {
        let a = square_path(100.0);
        // Same square, but starting at a different corner and wound in reverse
        let mut b = VectorPath::new();
        b.move_to(100.0, 100.0)
            .line_to(100.0, 0.0)
            .line_to(0.0, 0.0)
            .line_to(0.0, 100.0)
            .close();

        let tween = ShapeTween::from_paths(&a, &b, 32, true);
        let mid = tween.morph_points(0.5);
        // Identical geometry aligned cleanly => every midpoint vertex stays on the square perimeter
        for (x, y) in mid {
            let on_edge = x.abs() < 1e-2
                || (x - 100.0).abs() < 1e-2
                || y.abs() < 1e-2
                || (y - 100.0).abs() < 1e-2;
            assert!(on_edge, "unexpected twisted midpoint vertex ({x}, {y})");
        }
    }

    #[test]
    fn shape_tween_morphs_triangle_to_square() {
        let mut tri = VectorPath::new();
        tri.move_to(50.0, 0.0)
            .line_to(100.0, 100.0)
            .line_to(0.0, 100.0)
            .close();
        let sq = square_path(100.0);

        let tween = ShapeTween::from_paths(&tri, &sq, 24, true);
        assert_eq!(tween.vertex_count(), 24);
        let path_mid = tween.morph(0.5);
        assert!(!path_mid.commands.is_empty());
    }

    #[test]
    fn motion_guide_constant_speed_and_tangent() {
        let mut path = VectorPath::new();
        path.move_to(0.0, 0.0)
            .line_to(100.0, 0.0)
            .line_to(100.0, 100.0);

        let guide = MotionGuide::from_path(&path, 8);
        assert!((guide.total_length() - 200.0).abs() < 1e-3);

        let q1 = guide.sample(0.25);
        assert!((q1.x - 50.0).abs() < 1e-3);
        assert!(q1.y.abs() < 1e-3);
        assert!(q1.angle_rad.abs() < 1e-3); // heading +X (0 rad)

        let q3 = guide.sample(0.75);
        assert!((q3.x - 100.0).abs() < 1e-3);
        assert!((q3.y - 50.0).abs() < 1e-3);
        assert!((q3.angle_rad - std::f32::consts::FRAC_PI_2).abs() < 1e-3); // heading +Y (90 deg)
    }

    #[test]
    fn motion_guide_handles_bezier_and_serde() {
        let mut curve = VectorPath::new();
        curve.move_to(0.0, 0.0).quad_to(50.0, 100.0, 100.0, 0.0);
        let guide = MotionGuide::from_path(&curve, 24);
        let mid = guide.sample(0.5);
        assert!((mid.x - 50.0).abs() < 1.0);
        assert!(mid.y > 45.0);

        let json = serde_json::to_string(&guide).unwrap();
        let decoded: MotionGuide = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, guide);
    }
}
