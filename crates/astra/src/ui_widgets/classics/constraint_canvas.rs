//! Garnet / Cassowary-inspired **Interactive Geometric Constraint Solver**.
//!
//! Declare geometric relationships (`Distance`, `Midpoint`, `Horizontal`, `Vertical`,
//! `OnCircle`, `Coincident`, `Collinear`) over canvas points; dragging any handle
//! iteratively projects the system so linkages, math proofs, and physics diagrams
//! remain snapped together in real time.

use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};

/// Handle to a point in a [`ConstraintSystem`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GeoPointId(pub usize);

/// A 2D point manipulated by a [`ConstraintSystem`].
#[derive(Debug, Clone, PartialEq)]
pub struct GeoPoint {
    pub label: String,
    pub x: f32,
    pub y: f32,
    pub pinned: bool,
}

/// Declarative geometric constraint enforced during [`ConstraintSystem::solve`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GeoConstraint {
    /// Keeps Euclidean distance between `a` and `b` equal to `length`.
    Distance {
        a: GeoPointId,
        b: GeoPointId,
        length: f32,
    },
    /// Keeps `mid` at the exact midpoint of `a` and `b`.
    Midpoint {
        a: GeoPointId,
        b: GeoPointId,
        mid: GeoPointId,
    },
    /// Keeps `a.y == b.y`.
    Horizontal { a: GeoPointId, b: GeoPointId },
    /// Keeps `a.x == b.x`.
    Vertical { a: GeoPointId, b: GeoPointId },
    /// Constrains `point` to lie on the circle centered at `center` with `radius`.
    OnCircle {
        point: GeoPointId,
        center: GeoPointId,
        radius: f32,
    },
    /// Keeps `a` and `b` at the same coordinates.
    Coincident { a: GeoPointId, b: GeoPointId },
    /// Projects `c` onto the infinite line passing through `a` and `b`.
    Collinear {
        a: GeoPointId,
        b: GeoPointId,
        c: GeoPointId,
    },
}

/// Iterative Gauss-Seidel geometric constraint solver for interactive diagrams.
#[derive(Debug, Clone, Default)]
pub struct ConstraintSystem {
    points: Vec<GeoPoint>,
    constraints: Vec<GeoConstraint>,
}

impl ConstraintSystem {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a 2D point and returns its [`GeoPointId`].
    pub fn add_point(
        &mut self,
        label: impl Into<String>,
        x: f32,
        y: f32,
        pinned: bool,
    ) -> GeoPointId {
        let id = GeoPointId(self.points.len());
        self.points.push(GeoPoint {
            label: label.into(),
            x,
            y,
            pinned,
        });
        id
    }

    /// Adds a [`GeoConstraint`] to the system.
    pub fn add_constraint(&mut self, constraint: GeoConstraint) {
        self.constraints.push(constraint);
    }

    #[must_use]
    pub fn point(&self, id: GeoPointId) -> Option<&GeoPoint> {
        self.points.get(id.0)
    }

    /// Moves `id` to `(x, y)` (temporarily pinning it) and solves all constraints.
    pub fn drag_point(&mut self, id: GeoPointId, x: f32, y: f32, iterations: usize) {
        let Some(p) = self.points.get_mut(id.0) else {
            return;
        };
        let was_pinned = p.pinned;
        p.x = x;
        p.y = y;
        p.pinned = true;
        self.solve(iterations);
        if let Some(p) = self.points.get_mut(id.0) {
            p.pinned = was_pinned;
        }
    }

    /// Runs `iterations` passes of geometric constraint projection.
    pub fn solve(&mut self, iterations: usize) {
        let count = iterations.max(1);
        for _ in 0..count {
            for idx in 0..self.constraints.len() {
                let c = self.constraints[idx];
                self.project_one(c);
            }
        }
    }

    fn weights(&self, a: GeoPointId, b: GeoPointId) -> (f32, f32) {
        let pa = self.points.get(a.0).is_some_and(|p| p.pinned);
        let pb = self.points.get(b.0).is_some_and(|p| p.pinned);
        match (pa, pb) {
            (true, true) => (0.0, 0.0),
            (true, false) => (0.0, 1.0),
            (false, true) => (1.0, 0.0),
            (false, false) => (0.5, 0.5),
        }
    }

    fn project_one(&mut self, c: GeoConstraint) {
        let n = self.points.len();
        match c {
            GeoConstraint::Distance { a, b, length } => {
                if a.0 >= n || b.0 >= n {
                    return;
                }
                let (wa, wb) = self.weights(a, b);
                if wa + wb == 0.0 {
                    return;
                }
                let dx = self.points[b.0].x - self.points[a.0].x;
                let dy = self.points[b.0].y - self.points[a.0].y;
                let dist = (dx * dx + dy * dy).sqrt();
                let (ux, uy) = if dist > 1e-5 {
                    (dx / dist, dy / dist)
                } else {
                    (1.0, 0.0)
                };
                let diff = dist - length.max(0.0);
                self.points[a.0].x += ux * diff * wa;
                self.points[a.0].y += uy * diff * wa;
                self.points[b.0].x -= ux * diff * wb;
                self.points[b.0].y -= uy * diff * wb;
            }
            GeoConstraint::Midpoint { a, b, mid } => {
                if a.0 >= n || b.0 >= n || mid.0 >= n {
                    return;
                }
                if !self.points[mid.0].pinned {
                    self.points[mid.0].x = (self.points[a.0].x + self.points[b.0].x) * 0.5;
                    self.points[mid.0].y = (self.points[a.0].y + self.points[b.0].y) * 0.5;
                }
            }
            GeoConstraint::Horizontal { a, b } => {
                if a.0 >= n || b.0 >= n {
                    return;
                }
                let (wa, wb) = self.weights(a, b);
                let diff = self.points[b.0].y - self.points[a.0].y;
                self.points[a.0].y += diff * wa;
                self.points[b.0].y -= diff * wb;
            }
            GeoConstraint::Vertical { a, b } => {
                if a.0 >= n || b.0 >= n {
                    return;
                }
                let (wa, wb) = self.weights(a, b);
                let diff = self.points[b.0].x - self.points[a.0].x;
                self.points[a.0].x += diff * wa;
                self.points[b.0].x -= diff * wb;
            }
            GeoConstraint::OnCircle {
                point,
                center,
                radius,
            } => {
                if point.0 >= n || center.0 >= n || self.points[point.0].pinned {
                    return;
                }
                let cx = self.points[center.0].x;
                let cy = self.points[center.0].y;
                let dx = self.points[point.0].x - cx;
                let dy = self.points[point.0].y - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                let (ux, uy) = if dist > 1e-5 {
                    (dx / dist, dy / dist)
                } else {
                    (1.0, 0.0)
                };
                let r = radius.max(0.0);
                self.points[point.0].x = cx + ux * r;
                self.points[point.0].y = cy + uy * r;
            }
            GeoConstraint::Coincident { a, b } => {
                if a.0 >= n || b.0 >= n {
                    return;
                }
                let (wa, wb) = self.weights(a, b);
                let dx = self.points[b.0].x - self.points[a.0].x;
                let dy = self.points[b.0].y - self.points[a.0].y;
                self.points[a.0].x += dx * wa;
                self.points[a.0].y += dy * wa;
                self.points[b.0].x -= dx * wb;
                self.points[b.0].y -= dy * wb;
            }
            GeoConstraint::Collinear { a, b, c } => {
                if a.0 >= n || b.0 >= n || c.0 >= n || self.points[c.0].pinned {
                    return;
                }
                let ax = self.points[a.0].x;
                let ay = self.points[a.0].y;
                let vx = self.points[b.0].x - ax;
                let vy = self.points[b.0].y - ay;
                let len_sq = vx * vx + vy * vy;
                if len_sq <= 1e-6 {
                    return;
                }
                let t = ((self.points[c.0].x - ax) * vx + (self.points[c.0].y - ay) * vy) / len_sq;
                self.points[c.0].x = ax + t * vx;
                self.points[c.0].y = ay + t * vy;
            }
        }
    }

    /// Computes total residual constraint error in pixels (near `0.0` when converged).
    #[must_use]
    pub fn residual_error(&self) -> f32 {
        let mut total = 0.0_f32;
        for c in &self.constraints {
            match *c {
                GeoConstraint::Distance { a, b, length } => {
                    if let (Some(pa), Some(pb)) = (self.point(a), self.point(b)) {
                        let d = ((pb.x - pa.x).powi(2) + (pb.y - pa.y).powi(2)).sqrt();
                        total += (d - length).abs();
                    }
                }
                GeoConstraint::Midpoint { a, b, mid } => {
                    if let (Some(pa), Some(pb), Some(pm)) =
                        (self.point(a), self.point(b), self.point(mid))
                    {
                        let mx = (pa.x + pb.x) * 0.5;
                        let my = (pa.y + pb.y) * 0.5;
                        total += ((pm.x - mx).powi(2) + (pm.y - my).powi(2)).sqrt();
                    }
                }
                GeoConstraint::Horizontal { a, b } => {
                    if let (Some(pa), Some(pb)) = (self.point(a), self.point(b)) {
                        total += (pb.y - pa.y).abs();
                    }
                }
                GeoConstraint::Vertical { a, b } => {
                    if let (Some(pa), Some(pb)) = (self.point(a), self.point(b)) {
                        total += (pb.x - pa.x).abs();
                    }
                }
                GeoConstraint::OnCircle {
                    point,
                    center,
                    radius,
                } => {
                    if let (Some(pp), Some(pc)) = (self.point(point), self.point(center)) {
                        let d = ((pp.x - pc.x).powi(2) + (pp.y - pc.y).powi(2)).sqrt();
                        total += (d - radius).abs();
                    }
                }
                GeoConstraint::Coincident { a, b } => {
                    if let (Some(pa), Some(pb)) = (self.point(a), self.point(b)) {
                        total += ((pb.x - pa.x).powi(2) + (pb.y - pa.y).powi(2)).sqrt();
                    }
                }
                GeoConstraint::Collinear { a, b, c } => {
                    if let (Some(pa), Some(pb), Some(pc)) =
                        (self.point(a), self.point(b), self.point(c))
                    {
                        let vx = pb.x - pa.x;
                        let vy = pb.y - pa.y;
                        let len = (vx * vx + vy * vy).sqrt();
                        if len > 1e-5 {
                            let cross = ((pc.x - pa.x) * vy - (pc.y - pa.y) * vx).abs();
                            total += cross / len;
                        }
                    }
                }
            }
        }
        total
    }

    /// Renders constraints and points (pinned anchors vs draggable handles) onto `ctx`.
    pub fn render(&self, ctx: &mut DrawCtx<'_>, theme: &ThemeTokens) {
        for c in &self.constraints {
            if let GeoConstraint::Distance { a, b, .. }
            | GeoConstraint::Horizontal { a, b }
            | GeoConstraint::Vertical { a, b } = *c
            {
                if let (Some(pa), Some(pb)) = (self.point(a), self.point(b)) {
                    ctx.line(pa.x, pa.y, pb.x, pb.y, 2.0, theme.accent);
                }
            }
        }

        for p in &self.points {
            let color = if p.pinned {
                Color::rgba(0.95, 0.40, 0.30, 1.0)
            } else {
                Color::rgba(0.30, 0.85, 0.65, 1.0)
            };
            ctx.circle(p.x, p.y, 5.5, color);
            if !p.label.is_empty() {
                ctx.text(p.x + 8.0, p.y - 8.0, 64.0, 16.0, p.label.clone(), 11.0, theme.foreground);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{DisplayList, Rect};

    #[test]
    fn constraint_solver_maintains_linkage_distance_and_midpoint_under_drag() {
        let mut sys = ConstraintSystem::new();
        let a = sys.add_point("A", 0.0, 0.0, true);
        let b = sys.add_point("B", 100.0, 0.0, false);
        let m = sys.add_point("M", 50.0, 0.0, false);

        sys.add_constraint(GeoConstraint::Distance { a, b, length: 100.0 });
        sys.add_constraint(GeoConstraint::Midpoint { a, b, mid: m });

        // Drag B far away; solver snaps distance back to 100 and updates midpoint
        sys.drag_point(b, 0.0, 200.0, 20);
        // After releasing drag, run a solve so B settles onto radius 100 from pinned A
        sys.solve(20);

        let pb = sys.point(b).unwrap();
        let pm = sys.point(m).unwrap();
        let dist = (pb.x * pb.x + pb.y * pb.y).sqrt();
        assert!((dist - 100.0).abs() < 1e-2, "dist={dist}");
        assert!((pm.x - pb.x * 0.5).abs() < 1e-2);
        assert!((pm.y - pb.y * 0.5).abs() < 1e-2);
        assert!(sys.residual_error() < 1e-2);
    }

    #[test]
    fn constraint_solver_enforces_circle_and_renders_cleanly() {
        let mut sys = ConstraintSystem::new();
        let center = sys.add_point("O", 50.0, 50.0, true);
        let p = sys.add_point("P", 120.0, 50.0, false);
        sys.add_constraint(GeoConstraint::OnCircle {
            point: p,
            center,
            radius: 40.0,
        });
        sys.solve(10);

        let pp = sys.point(p).unwrap();
        assert!((pp.x - 90.0).abs() < 1e-3);
        assert!((pp.y - 50.0).abs() < 1e-3);

        let mut dl = DisplayList::new();
        let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 200.0, 200.0), &mut dl, None);
        sys.render(&mut ctx, &ThemeTokens::dark());
        assert!(!dl.is_empty());
    }
}
