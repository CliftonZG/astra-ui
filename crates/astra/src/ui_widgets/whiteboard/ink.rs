//! Apple PencilKit / `perfect-freehand`-inspired **Pressure-Sensitive Freehand Ink**.
//!
//! Converts raw pointer or stylus samples into smooth, tapered variable-width
//! calligraphy ribbon [`VectorPath`]s with Ramer-Douglas-Peucker simplification,
//! Chaikin corner-cutting smoothing, and automatic velocity-to-pressure fallback
//! for mouse and trackpad users.

use astra_render::VectorPath;

/// One raw pointer/stylus input sample along a freehand stroke.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InkSample {
    pub x: f32,
    pub y: f32,
    /// Normalized stylus pressure in `[0.0, 1.0]` (`0.5` if mouse/unknown).
    pub pressure: f32,
    /// Monotonic timestamp in seconds (used for velocity-based thinning on mice).
    pub time_secs: f32,
}

impl InkSample {
    #[must_use]
    pub const fn new(x: f32, y: f32, pressure: f32, time_secs: f32) -> Self {
        Self {
            x,
            y,
            pressure,
            time_secs,
        }
    }
}

/// Stylus/pen ribbon configuration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InkStyle {
    /// Base stroke diameter in world units.
    pub size: f32,
    /// How strongly pressure/velocity modulates width (`0.0` = monoline, `0.7` = expressive).
    pub thinning: f32,
    /// Chaikin smoothing passes (`0..=3`).
    pub smoothing_passes: usize,
    /// Ramer-Douglas-Peucker simplification epsilon in world units.
    pub simplify_epsilon: f32,
    /// Whether to simulate pressure from pointer speed when hardware pressure is constant.
    pub simulate_pressure: bool,
}

impl Default for InkStyle {
    fn default() -> Self {
        Self {
            size: 5.0,
            thinning: 0.55,
            smoothing_passes: 2,
            simplify_epsilon: 0.75,
            simulate_pressure: true,
        }
    }
}

/// Simplifies a sequence of [`InkSample`]s using Ramer-Douglas-Peucker while preserving endpoints.
#[must_use]
pub fn simplify_ink(samples: &[InkSample], epsilon: f32) -> Vec<InkSample> {
    if samples.len() <= 2 || epsilon <= 0.0 {
        return samples.to_vec();
    }
    let eps_sq = epsilon * epsilon;
    let mut keep = vec![false; samples.len()];
    keep[0] = true;
    keep[samples.len() - 1] = true;

    let mut stack = vec![(0_usize, samples.len() - 1)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 {
            continue;
        }
        let a = samples[start];
        let b = samples[end];
        let mut max_d2 = 0.0_f32;
        let mut max_idx = start;

        for (i, s) in samples.iter().enumerate().take(end).skip(start + 1) {
            let d2 = point_line_dist_sq(s.x, s.y, a.x, a.y, b.x, b.y);
            if d2 > max_d2 {
                max_d2 = d2;
                max_idx = i;
            }
        }

        if max_d2 > eps_sq {
            keep[max_idx] = true;
            stack.push((start, max_idx));
            stack.push((max_idx, end));
        }
    }

    samples
        .iter()
        .zip(keep)
        .filter_map(|(&s, k)| k.then_some(s))
        .collect()
}

/// Applies `passes` iterations of Chaikin corner-cutting smoothing to [`InkSample`]s.
#[must_use]
pub fn smooth_ink(samples: &[InkSample], passes: usize) -> Vec<InkSample> {
    let mut current = samples.to_vec();
    for _ in 0..passes.min(4) {
        if current.len() < 3 {
            break;
        }
        let mut next = Vec::with_capacity(current.len() * 2);
        next.push(current[0]);
        for pair in current.windows(2) {
            let a = pair[0];
            let b = pair[1];
            next.push(InkSample {
                x: a.x * 0.75 + b.x * 0.25,
                y: a.y * 0.75 + b.y * 0.25,
                pressure: a.pressure * 0.75 + b.pressure * 0.25,
                time_secs: a.time_secs * 0.75 + b.time_secs * 0.25,
            });
            next.push(InkSample {
                x: a.x * 0.25 + b.x * 0.75,
                y: a.y * 0.25 + b.y * 0.75,
                pressure: a.pressure * 0.25 + b.pressure * 0.75,
                time_secs: a.time_secs * 0.25 + b.time_secs * 0.75,
            });
        }
        if let Some(&last) = current.last() {
            next.push(last);
        }
        current = next;
    }
    current
}

/// Converts raw [`InkSample`]s into a closed variable-width calligraphy ribbon [`VectorPath`].
#[must_use]
pub fn build_ink_ribbon(samples: &[InkSample], style: InkStyle) -> VectorPath {
    let mut path = VectorPath::new();
    if samples.is_empty() {
        return path;
    }

    let base_r = (style.size * 0.5).max(0.5);
    if samples.len() == 1 {
        let s = samples[0];
        let steps = 12;
        for i in 0..steps {
            let a = (i as f32 / steps as f32) * std::f32::consts::TAU;
            let px = s.x + base_r * a.cos();
            let py = s.y + base_r * a.sin();
            if i == 0 {
                path.move_to(px, py);
            } else {
                path.line_to(px, py);
            }
        }
        path.close();
        return path;
    }

    let simplified = simplify_ink(samples, style.simplify_epsilon);
    let pts = smooth_ink(&simplified, style.smoothing_passes);
    if pts.len() < 2 {
        return path;
    }

    let thinning = style.thinning.clamp(0.0, 0.95);
    let mut left_edge = Vec::with_capacity(pts.len());
    let mut right_edge = Vec::with_capacity(pts.len());
    let mut prev_pressure = pts[0].pressure.clamp(0.05, 1.0);

    for i in 0..pts.len() {
        let p = pts[i];
        let (dx, dy) = if i == 0 {
            (pts[1].x - p.x, pts[1].y - p.y)
        } else if i + 1 == pts.len() {
            (p.x - pts[i - 1].x, p.y - pts[i - 1].y)
        } else {
            (pts[i + 1].x - pts[i - 1].x, pts[i + 1].y - pts[i - 1].y)
        };
        let len = (dx * dx + dy * dy).sqrt().max(1e-4);
        let nx = -dy / len;
        let ny = dx / len;

        let pressure = if style.simulate_pressure && i > 0 {
            let dt = (p.time_secs - pts[i - 1].time_secs).max(0.004);
            let seg_len = ((p.x - pts[i - 1].x).powi(2) + (p.y - pts[i - 1].y).powi(2)).sqrt();
            let speed = seg_len / dt; // px/sec
            let vel_pressure = (1.0 - (speed / 1800.0)).clamp(0.2, 1.0);
            let blended = prev_pressure * 0.65 + (p.pressure.clamp(0.05, 1.0) * 0.5 + vel_pressure * 0.5) * 0.35;
            prev_pressure = blended;
            blended
        } else {
            p.pressure.clamp(0.05, 1.0)
        };

        // Taper smoothly at very start and end of stroke
        let end_taper = if i == 0 || i + 1 == pts.len() {
            0.35
        } else {
            1.0
        };
        let radius = base_r * (1.0 - thinning * (1.0 - pressure)) * end_taper;
        left_edge.push((p.x + nx * radius, p.y + ny * radius));
        right_edge.push((p.x - nx * radius, p.y - ny * radius));
    }

    for (idx, &(x, y)) in left_edge.iter().enumerate() {
        if idx == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    for &(x, y) in right_edge.iter().rev() {
        path.line_to(x, y);
    }
    path.close();
    path
}

#[inline]
fn point_line_dist_sq(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let vx = x1 - x0;
    let vy = y1 - y0;
    let len_sq = vx * vx + vy * vy;
    if len_sq <= 1e-6 {
        return (px - x0).powi(2) + (py - y0).powi(2);
    }
    let t = (((px - x0) * vx + (py - y0) * vy) / len_sq).clamp(0.0, 1.0);
    let cx = x0 + t * vx;
    let cy = y0 + t * vy;
    (px - cx).powi(2) + (py - cy).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplify_ink_collapses_collinear_samples() {
        let samples: Vec<InkSample> = (0..10)
            .map(|i| InkSample::new(i as f32 * 10.0, 0.0, 0.5, i as f32 * 0.016))
            .collect();
        let simplified = simplify_ink(&samples, 0.5);
        assert_eq!(simplified.len(), 2);
        assert_eq!(simplified[0].x, 0.0);
        assert_eq!(simplified[1].x, 90.0);
    }

    #[test]
    fn build_ink_ribbon_generates_closed_variable_width_contour() {
        let samples = vec![
            InkSample::new(0.0, 0.0, 0.2, 0.00),
            InkSample::new(20.0, 10.0, 0.9, 0.02),
            InkSample::new(50.0, 5.0, 0.8, 0.04),
            InkSample::new(80.0, 20.0, 0.3, 0.06),
        ];
        let ribbon = build_ink_ribbon(&samples, InkStyle::default());
        assert!(ribbon.commands.len() >= 10);
    }
}
