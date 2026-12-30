use super::*;

impl RgbaCanvas {
    /// Fills a rounded rect (or its `border`-wide ring when `border > 0`) using `paint(px, py)`.
    pub(super) fn fill_shape(
        &mut self,
        r: Rect,
        radius: f32,
        border: f32,
        paint: impl Fn(f32, f32) -> [f32; 4],
    ) {
        let b = self.bounds(r, 1.0);
        for y in b.y0..b.y1 {
            for x in b.x0..b.x1 {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let d = rrect_dist(cx, cy, r, radius);
                let mut cov = coverage(d);
                if border > 0.0 {
                    cov = (cov - coverage(d + border)).max(0.0);
                }
                if cov > 0.0 {
                    let c = paint(cx, cy);
                    self.blend(x, y, [c[0], c[1], c[2]], c[3] * cov);
                }
            }
        }
    }

    pub(crate) fn fill_solid(&mut self, r: Rect, radius: f32, border: f32, color: ColorRgba) {
        let c = rgba(color);
        self.fill_shape(r, radius, border, |_, _| c);
    }

    pub(super) fn ripple(&mut self, r: Rect, radius: f32, center: (f32, f32), ripple_radius: f32, color: ColorRgba) {
        if ripple_radius <= 0.0 || color.a <= 0.0 {
            return;
        }
        let b = self.bounds(r, 1.0);
        for y in b.y0..b.y1 {
            for x in b.x0..b.x1 {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let box_cov = coverage(rrect_dist(cx, cy, r, radius));
                if box_cov <= 0.0 {
                    continue;
                }
                let dist = (cx - center.0).hypot(cy - center.1) - ripple_radius;
                let rip_cov = coverage(dist);
                if rip_cov > 0.0 {
                    self.blend(x, y, [color.r, color.g, color.b], color.a * box_cov * rip_cov);
                }
            }
        }
    }

    pub(super) fn shadow(&mut self, r: Rect, radius: f32, blur: f32, color: ColorRgba) {
        let blur = blur.max(1.0);
        let b = self.bounds(r, blur);
        for y in b.y0..b.y1 {
            for x in b.x0..b.x1 {
                let d = rrect_dist(x as f32 + 0.5, y as f32 + 0.5, r, radius);
                let t = (0.5 - d / (2.0 * blur)).clamp(0.0, 1.0);
                let a = color.a * t * t * (3.0 - 2.0 * t);
                if a > 0.0 {
                    self.blend(x, y, [color.r, color.g, color.b], a);
                }
            }
        }
    }

    /// Fills an arbitrary polygon (even-odd) in physical pixels with exact horizontal and
    /// 4x vertical subsample coverage.
    pub fn fill_polygon(&mut self, pts: &[(f32, f32)], color: ColorRgba) {
        const SUB: usize = 4;
        if pts.len() < 3 {
            return;
        }
        let min_y = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let max_y = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        let (y0, y1) = (
            (min_y.floor() as i32).max(self.clip.y0),
            (max_y.ceil() as i32).min(self.clip.y1),
        );
        let w = self.width as usize;
        let (mut acc, mut xs) = (vec![0.0_f32; w], Vec::<f32>::new());
        for py in y0..y1 {
            acc.fill(0.0);
            for s in 0..SUB {
                let sy = py as f32 + (s as f32 + 0.5) / SUB as f32;
                xs.clear();
                for (a, b) in pts.iter().zip(pts.iter().cycle().skip(1)) {
                    if (a.1 <= sy && b.1 > sy) || (b.1 <= sy && a.1 > sy) {
                        xs.push(a.0 + (sy - a.1) / (b.1 - a.1) * (b.0 - a.0));
                    }
                }
                xs.sort_by(f32::total_cmp);
                for pair in xs.as_chunks::<2>().0 {
                    let (l, r) = (pair[0].max(0.0), pair[1].min(w as f32));
                    let mut px = l.floor() as usize;
                    while (px as f32) < r && px < w {
                        acc[px] += ((px as f32 + 1.0).min(r) - (px as f32).max(l)).max(0.0);
                        px += 1;
                    }
                }
            }
            for px in self.clip.x0.max(0)..self.clip.x1 {
                let cov = acc[px as usize] / SUB as f32;
                if cov > 0.0 {
                    self.blend(px, py, [color.r, color.g, color.b], color.a * cov);
                }
            }
        }
    }

    /// Blends an 8-bit coverage `mask` region `(x, y, w, h)` at `dst` tinted with `color`.
    pub fn blit_mask(
        &mut self,
        mask: &[u8],
        stride: usize,
        src: (usize, usize, usize, usize),
        dst: (i32, i32),
        color: ColorRgba,
    ) {
        let (sx, sy, w, h) = src;
        for row in 0..h {
            for col in 0..w {
                let Some(&m) = mask.get((sy + row) * stride + sx + col) else {
                    continue;
                };
                if m > 0 {
                    let a = color.a * f32::from(m) / 255.0;
                    self.blend(
                        dst.0 + col as i32,
                        dst.1 + row as i32,
                        [color.r, color.g, color.b],
                        a,
                    );
                }
            }
        }
    }
}
