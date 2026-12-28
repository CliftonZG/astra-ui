//! Flash-inspired **9-Slice Vector & Patch Scaling** (`Scale9Grid`) and
//! **Exact Vector Hit-Testing** (`hit_test_path`, `hit_test_stroke`, `path_bounds`)
//! built directly on [`VectorPath`] and [`Rect`].
//!
//! - `Scale9Grid` reproduces Flash's `DisplayObject.scale9Grid`: corners stay
//!   unscaled, edges stretch along a single axis, and the center stretches freely
//!   for both vector contours (`warp_path`) and 9-patch textures (`subdivide`).
//! - `hit_test_path` reproduces Flash's `hitTestPoint(x, y, shapeFlag = true)`
//!   with exact `NonZero` winding and `EvenOdd` ray-cast tests against arbitrary
//!   curved [`VectorPath`] shapes, plus `hit_test_stroke` for clicking thin curves
//!   and graph edges.

use super::surface_fx::{FillRule, PathCmd, VectorPath};
use crate::Rect;
use serde::{Deserialize, Serialize};

/// Insets defining the unscaled corner regions of a 9-slice grid.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scale9Grid {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// One of the 9 source-to-destination sub-rectangles produced by [`Scale9Grid::subdivide`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Scale9Patch {
    pub src: Rect,
    pub dst: Rect,
}

impl Scale9Grid {
    /// Creates a 9-slice grid with independent edge insets (clamped non-negative).
    #[must_use]
    pub fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left: left.max(0.0),
            top: top.max(0.0),
            right: right.max(0.0),
            bottom: bottom.max(0.0),
        }
    }

    /// Creates a symmetric 9-slice grid with equal insets on all four sides.
    #[must_use]
    pub fn uniform(inset: f32) -> Self {
        let i = inset.max(0.0);
        Self {
            left: i,
            top: i,
            right: i,
            bottom: i,
        }
    }

    /// Maps a 1D coordinate `v` from `[src_min, src_min + src_len]` into
    /// `[dst_min, dst_min + dst_len]` while preserving `inset_a` and `inset_b`.
    #[inline]
    fn map_axis(
        v: f32,
        src_min: f32,
        src_len: f32,
        dst_min: f32,
        dst_len: f32,
        inset_a: f32,
        inset_b: f32,
    ) -> f32 {
        if src_len <= 1e-6 {
            return dst_min;
        }
        let local = v - src_min;
        let sum_insets = inset_a + inset_b;

        // If destination or source is narrower than the combined insets, scale proportionally.
        if sum_insets <= 1e-6 || dst_len <= sum_insets || src_len <= sum_insets {
            return dst_min + (local / src_len) * dst_len;
        }

        if local <= inset_a {
            dst_min + local
        } else if local >= src_len - inset_b {
            dst_min + dst_len - (src_len - local)
        } else {
            let src_mid = src_len - sum_insets;
            let dst_mid = dst_len - sum_insets;
            let t = (local - inset_a) / src_mid;
            dst_min + inset_a + t * dst_mid
        }
    }

    /// Maps a point `(x, y)` from `src` space into `dst` space under 9-slice rules.
    #[must_use]
    pub fn map_point(&self, x: f32, y: f32, src: Rect, dst: Rect) -> (f32, f32) {
        (
            Self::map_axis(x, src.x, src.width, dst.x, dst.width, self.left, self.right),
            Self::map_axis(
                y,
                src.y,
                src.height,
                dst.y,
                dst.height,
                self.top,
                self.bottom,
            ),
        )
    }

    /// Warps every vertex and Bezier control point of `path` from `src` bounds into `dst`
    /// bounds while keeping the four corner regions undistorted.
    #[must_use]
    pub fn warp_path(&self, path: &VectorPath, src: Rect, dst: Rect) -> VectorPath {
        let mut out = VectorPath::new();
        for cmd in &path.commands {
            match *cmd {
                PathCmd::MoveTo(x, y) => {
                    let (nx, ny) = self.map_point(x, y, src, dst);
                    out.move_to(nx, ny);
                }
                PathCmd::LineTo(x, y) => {
                    let (nx, ny) = self.map_point(x, y, src, dst);
                    out.line_to(nx, ny);
                }
                PathCmd::QuadTo { cx, cy, x, y } => {
                    let (ncx, ncy) = self.map_point(cx, cy, src, dst);
                    let (nx, ny) = self.map_point(x, y, src, dst);
                    out.quad_to(ncx, ncy, nx, ny);
                }
                PathCmd::CubicTo { c1x, c1y, c2x, c2y, x, y } => {
                    let (nc1x, nc1y) = self.map_point(c1x, c1y, src, dst);
                    let (nc2x, nc2y) = self.map_point(c2x, c2y, src, dst);
                    let (nx, ny) = self.map_point(x, y, src, dst);
                    out.cubic_to(nc1x, nc1y, nc2x, nc2y, nx, ny);
                }
                PathCmd::Close => {
                    out.close();
                }
            }
        }
        out
    }

    /// Subdivides `src` and `dst` into 9 row-major `[top-left .. bottom-right]` patches
    /// for 9-slice textured or panel rendering.
    #[must_use]
    pub fn subdivide(&self, src: Rect, dst: Rect) -> [Scale9Patch; 9] {
        let sx_scale = if self.left + self.right > dst.width && self.left + self.right > 1e-6 {
            dst.width / (self.left + self.right)
        } else {
            1.0
        };
        let sy_scale = if self.top + self.bottom > dst.height && self.top + self.bottom > 1e-6 {
            dst.height / (self.top + self.bottom)
        } else {
            1.0
        };

        let sl = self.left.min(src.width);
        let sr = self.right.min((src.width - sl).max(0.0));
        let st = self.top.min(src.height);
        let sb = self.bottom.min((src.height - st).max(0.0));

        let dl = sl * sx_scale;
        let dr = sr * sx_scale;
        let dt = st * sy_scale;
        let db = sb * sy_scale;

        let sx = [src.x, src.x + sl, src.x + src.width - sr, src.x + src.width];
        let sy = [
            src.y,
            src.y + st,
            src.y + src.height - sb,
            src.y + src.height,
        ];
        let dx = [dst.x, dst.x + dl, dst.x + dst.width - dr, dst.x + dst.width];
        let dy = [
            dst.y,
            dst.y + dt,
            dst.y + dst.height - db,
            dst.y + dst.height,
        ];

        let mut patches = [Scale9Patch {
            src: Rect::new(0.0, 0.0, 0.0, 0.0),
            dst: Rect::new(0.0, 0.0, 0.0, 0.0),
        }; 9];

        for row in 0..3 {
            for col in 0..3 {
                patches[row * 3 + col] = Scale9Patch {
                    src: Rect::new(
                        sx[col],
                        sy[row],
                        (sx[col + 1] - sx[col]).max(0.0),
                        (sy[row + 1] - sy[row]).max(0.0),
                    ),
                    dst: Rect::new(
                        dx[col],
                        dy[row],
                        (dx[col + 1] - dx[col]).max(0.0),
                        (dy[row + 1] - dy[row]).max(0.0),
                    ),
                };
            }
        }

        patches
    }
}

/// Computes the tight axis-aligned bounding box of a [`VectorPath`] after flattening curves.
#[must_use]
pub fn path_bounds(path: &VectorPath, curve_steps: usize) -> Option<Rect> {
    let segs = path.flatten(curve_steps.max(2));
    if segs.is_empty() {
        return None;
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (a, b) in segs {
        min_x = min_x.min(a.0).min(b.0);
        min_y = min_y.min(a.1).min(b.1);
        max_x = max_x.max(a.0).max(b.0);
        max_y = max_y.max(a.1).max(b.1);
    }
    Some(Rect::new(min_x, min_y, max_x - min_x, max_y - min_y))
}

/// Exact point-in-shape hit test (`shapeFlag = true`) supporting both [`FillRule::NonZero`]
/// (winding number) and [`FillRule::EvenOdd`] (ray parity) on arbitrary curved [`VectorPath`]s.
#[must_use]
pub fn hit_test_path(
    path: &VectorPath,
    px: f32,
    py: f32,
    fill_rule: FillRule,
    curve_steps: usize,
) -> bool {
    let segs = path.flatten(curve_steps.max(4));
    if segs.is_empty() {
        return false;
    }

    match fill_rule {
        FillRule::EvenOdd => {
            let mut inside = false;
            for ((x0, y0), (x1, y1)) in segs {
                let crosses_y = (y0 > py) != (y1 > py);
                if crosses_y {
                    let denom = y1 - y0;
                    if denom.abs() > f32::EPSILON {
                        let x_intersect = x0 + (py - y0) * (x1 - x0) / denom;
                        if px < x_intersect {
                            inside = !inside;
                        }
                    }
                }
            }
            inside
        }
        FillRule::NonZero => {
            let mut winding = 0_i32;
            for ((x0, y0), (x1, y1)) in segs {
                if y0 <= py {
                    if y1 > py && is_left(x0, y0, x1, y1, px, py) > 0.0 {
                        winding += 1;
                    }
                } else if y1 <= py && is_left(x0, y0, x1, y1, px, py) < 0.0 {
                    winding -= 1;
                }
            }
            winding != 0
        }
    }
}

#[inline]
fn is_left(x0: f32, y0: f32, x1: f32, y1: f32, px: f32, py: f32) -> f32 {
    (x1 - x0) * (py - y0) - (px - x0) * (y1 - y0)
}

/// Exact point-to-stroke hit test returning `true` if `(px, py)` lies within `tolerance`
/// pixels of any flattened segment of `path`.
#[must_use]
pub fn hit_test_stroke(
    path: &VectorPath,
    px: f32,
    py: f32,
    tolerance: f32,
    curve_steps: usize,
) -> bool {
    let tol = tolerance.max(0.0);
    let tol_sq = tol * tol;
    for ((x0, y0), (x1, y1)) in path.flatten(curve_steps.max(4)) {
        if dist_sq_point_segment(px, py, x0, y0, x1, y1) <= tol_sq {
            return true;
        }
    }
    false
}

#[inline]
fn dist_sq_point_segment(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let vx = x1 - x0;
    let vy = y1 - y0;
    let wx = px - x0;
    let wy = py - y0;
    let len_sq = vx * vx + vy * vy;
    if len_sq <= f32::EPSILON {
        return wx * wx + wy * wy;
    }
    let t = ((wx * vx + wy * vy) / len_sq).clamp(0.0, 1.0);
    let cx = x0 + t * vx;
    let cy = y0 + t * vy;
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale9_warp_preserves_corner_chamfer_while_stretching_center() {
        // 100x100 chamfered panel with 12px chamfered corners
        let src = Rect::new(0.0, 0.0, 100.0, 100.0);
        let mut panel = VectorPath::new();
        panel
            .move_to(12.0, 0.0)
            .line_to(88.0, 0.0)
            .line_to(100.0, 12.0)
            .line_to(100.0, 88.0)
            .line_to(88.0, 100.0)
            .line_to(12.0, 100.0)
            .line_to(0.0, 88.0)
            .line_to(0.0, 12.0)
            .close();

        let grid = Scale9Grid::uniform(16.0);
        let dst = Rect::new(20.0, 10.0, 300.0, 140.0);
        let warped = grid.warp_path(&panel, src, dst);

        // First vertex (12, 0) is inside top-left corner -> stays 12px from dst.x
        assert_eq!(warped.commands[0], PathCmd::MoveTo(32.0, 10.0));
        // Second vertex (88, 0) is inside top-right corner -> stays 12px from dst right edge (320 - 12 = 308)
        assert_eq!(warped.commands[1], PathCmd::LineTo(308.0, 10.0));
        // Third vertex (100, 12) -> right edge, 12px from top (320, 22)
        assert_eq!(warped.commands[2], PathCmd::LineTo(320.0, 22.0));
    }

    #[test]
    fn scale9_subdivide_covers_entire_destination_rect() {
        let grid = Scale9Grid::new(10.0, 12.0, 14.0, 16.0);
        let src = Rect::new(0.0, 0.0, 64.0, 64.0);
        let dst = Rect::new(5.0, 8.0, 200.0, 120.0);
        let patches = grid.subdivide(src, dst);

        // Top-left corner stays exact size
        assert_eq!(patches[0].dst, Rect::new(5.0, 8.0, 10.0, 12.0));
        // Center patch gets remaining width (200 - 24 = 176) and height (120 - 28 = 92)
        assert_eq!(patches[4].dst, Rect::new(15.0, 20.0, 176.0, 92.0));
        // Bottom-right corner stays exact size at far corner
        assert_eq!(patches[8].dst, Rect::new(191.0, 112.0, 14.0, 16.0));
    }

    #[test]
    fn hit_test_path_distinguishes_donut_hole_under_even_odd() {
        let mut donut = VectorPath::new();
        // Outer 100x100 square
        donut
            .move_to(0.0, 0.0)
            .line_to(100.0, 0.0)
            .line_to(100.0, 100.0)
            .line_to(0.0, 100.0)
            .close();
        // Inner 40x40 hole
        donut
            .move_to(30.0, 30.0)
            .line_to(70.0, 30.0)
            .line_to(70.0, 70.0)
            .line_to(30.0, 70.0)
            .close();

        assert!(hit_test_path(&donut, 15.0, 50.0, FillRule::EvenOdd, 8));
        assert!(!hit_test_path(&donut, 50.0, 50.0, FillRule::EvenOdd, 8));
        assert!(!hit_test_path(&donut, 120.0, 50.0, FillRule::EvenOdd, 8));
        // Same-winding inner square is filled under NonZero
        assert!(hit_test_path(&donut, 50.0, 50.0, FillRule::NonZero, 8));
    }

    #[test]
    fn hit_test_stroke_detects_curved_path_proximity() {
        let mut curve = VectorPath::new();
        curve.move_to(0.0, 0.0).quad_to(50.0, 100.0, 100.0, 0.0);

        // At t=0.5, quadratic Bezier midpoint is (50, 50)
        assert!(hit_test_stroke(&curve, 50.0, 52.0, 4.0, 16));
        assert!(!hit_test_stroke(&curve, 50.0, 20.0, 4.0, 16));

        let bounds = path_bounds(&curve, 16).unwrap();
        assert!((bounds.x - 0.0).abs() < 1e-3);
        assert!((bounds.width - 100.0).abs() < 1e-3);
        assert!(bounds.height >= 49.0);
    }
}
