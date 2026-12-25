//! Anti-aliased CPU vector graph rasterizers (`Line`, `CubicBezier`, `Circle`) for [`RgbaCanvas`].

use crate::raster::RgbaCanvas;
use astra_render::{ColorRgba, Rect};

fn coverage(dist: f32) -> f32 {
    (0.5 - dist).clamp(0.0, 1.0)
}

fn seg_dist(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (pax, pay) = (px - a.0, py - a.1);
    let (bax, bay) = (b.0 - a.0, b.1 - a.1);
    let denom = bax * bax + bay * bay;
    let h = if denom > 1e-6 {
        ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (pax - bax * h).hypot(pay - bay * h)
}

impl RgbaCanvas {
    /// Rasterizes an anti-aliased round-capped line segment in physical pixels.
    pub fn stroke_line(&mut self, start: (f32, f32), end: (f32, f32), width: f32, color: ColorRgba) {
        let half = (width * 0.5).max(0.25);
        let min_x = start.0.min(end.0) - half - 1.0;
        let min_y = start.1.min(end.1) - half - 1.0;
        let max_x = start.0.max(end.0) + half + 1.0;
        let max_y = start.1.max(end.1) + half + 1.0;
        let (x0, y0, x1, y1) = self.clipped_bounds(Rect::new(min_x, min_y, max_x - min_x, max_y - min_y));
        for y in y0..y1 {
            for x in x0..x1 {
                let d = seg_dist(x as f32 + 0.5, y as f32 + 0.5, start, end) - half;
                let cov = coverage(d);
                if cov > 0.0 {
                    self.blend(x, y, [color.r, color.g, color.b], color.a * cov);
                }
            }
        }
    }

    /// Rasterizes an anti-aliased cubic Bézier curve in physical pixels using exact min distance
    /// over a subdivided polyline (zero double-blending at segment joints).
    #[allow(clippy::too_many_arguments)]
    pub fn stroke_cubic_bezier(
        &mut self,
        p0: (f32, f32),
        p1: (f32, f32),
        p2: (f32, f32),
        p3: (f32, f32),
        width: f32,
        color: ColorRgba,
    ) {
        let half = (width * 0.5).max(0.25);
        let poly = (p1.0 - p0.0).hypot(p1.1 - p0.1)
            + (p2.0 - p1.0).hypot(p2.1 - p1.1)
            + (p3.0 - p2.0).hypot(p3.1 - p2.1);
        let steps = ((poly / 4.0).ceil() as usize).clamp(10, 64);
        let mut pts = Vec::with_capacity(steps + 1);
        let (mut min_x, mut min_y) = (f32::INFINITY, f32::INFINITY);
        let (mut max_x, mut max_y) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            let u2 = u * u;
            let t2 = t * t;
            let x = u2 * u * p0.0 + 3.0 * u2 * t * p1.0 + 3.0 * u * t2 * p2.0 + t2 * t * p3.0;
            let y = u2 * u * p0.1 + 3.0 * u2 * t * p1.1 + 3.0 * u * t2 * p2.1 + t2 * t * p3.1;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            pts.push((x, y));
        }
        let pad = half + 1.0;
        let (x0, y0, x1, y1) = self.clipped_bounds(Rect::new(
            min_x - pad,
            min_y - pad,
            (max_x - min_x) + pad * 2.0,
            (max_y - min_y) + pad * 2.0,
        ));
        for y in y0..y1 {
            for x in x0..x1 {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let mut best = f32::INFINITY;
                for seg in pts.windows(2) {
                    best = best.min(seg_dist(cx, cy, seg[0], seg[1]));
                }
                let cov = coverage(best - half);
                if cov > 0.0 {
                    self.blend(x, y, [color.r, color.g, color.b], color.a * cov);
                }
            }
        }
    }

    /// Rasterizes an anti-aliased circle with optional fill and/or stroke in physical pixels.
    pub fn draw_circle(
        &mut self,
        center: (f32, f32),
        radius: f32,
        fill: Option<ColorRgba>,
        stroke: Option<(f32, ColorRgba)>,
    ) {
        if radius <= 0.0 {
            return;
        }
        let r = Rect::new(center.0 - radius, center.1 - radius, radius * 2.0, radius * 2.0);
        if let Some(c) = fill {
            self.fill_solid(r, radius, 0.0, c);
        }
        if let Some((w, c)) = stroke {
            if w > 0.0 {
                self.fill_solid(r, radius, w, c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::RgbaCanvas;
    use astra_render::{ColorRgba, DisplayList, DrawCommand};

    #[test]
    fn vector_graph_primitives_rasterize_cleanly_on_cpu_canvas() {
        let bg = [12, 14, 18, 255];
        let cyan = ColorRgba { r: 0.2, g: 0.85, b: 0.95, a: 1.0 };
        let white = ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::Line {
            start: (4.0, 4.0),
            end: (36.0, 20.0),
            width: 2.0,
            color: cyan,
        });
        dl.push(DrawCommand::CubicBezier {
            p0: (4.0, 36.0),
            p1: (4.0, 56.0),
            p2: (36.0, 56.0),
            p3: (36.0, 76.0),
            width: 2.0,
            color: cyan,
        });
        dl.push(DrawCommand::Circle {
            center: (20.0, 56.0),
            radius: 5.0,
            fill: Some(cyan),
            stroke: Some((1.5, white)),
        });
        let mut cv = RgbaCanvas::new(48, 84, bg);
        cv.render(&dl, 1.0);
        // Circle center is cyan; line midpoint (20, 12) is lit; background corner untouched.
        assert!(cv.pixel(20, 56)[2] > 200);
        assert!(cv.pixel(20, 12)[2] > 150);
        assert_eq!(cv.pixel(0, 80), bg);
    }
}
