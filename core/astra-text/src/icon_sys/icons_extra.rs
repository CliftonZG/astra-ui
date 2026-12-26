//! Extended general-purpose analytic SDF vector icons (variants `24..=47`).

use crate::icons::{
    fill_cov, sd_circle, sd_poly, sd_rbox, sd_seg, seg_union, stroke_cov, VectorIcon,
};

pub(crate) fn icon_alpha_extra(icon: VectorIcon, x: f32, y: f32, sw: f32, aa: f32) -> f32 {
    match icon {
        VectorIcon::Home => {
            let roof = seg_union(x, y, &[(0.14, 0.48, 0.50, 0.16), (0.50, 0.16, 0.86, 0.48)]);
            let walls = seg_union(
                x,
                y,
                &[
                    (0.24, 0.42, 0.24, 0.84),
                    (0.24, 0.84, 0.76, 0.84),
                    (0.76, 0.84, 0.76, 0.42),
                ],
            );
            let door = sd_rbox(x, y, 0.50, 0.70, 0.10, 0.14, 0.02);
            stroke_cov(roof.min(walls).min(door), sw, aa)
        }
        VectorIcon::ArrowLeft => stroke_cov(
            seg_union(
                x,
                y,
                &[
                    (0.82, 0.50, 0.20, 0.50),
                    (0.44, 0.26, 0.20, 0.50),
                    (0.20, 0.50, 0.44, 0.74),
                ],
            ),
            sw * 1.1,
            aa,
        ),
        VectorIcon::ArrowRight => stroke_cov(
            seg_union(
                x,
                y,
                &[
                    (0.18, 0.50, 0.80, 0.50),
                    (0.56, 0.26, 0.80, 0.50),
                    (0.80, 0.50, 0.56, 0.74),
                ],
            ),
            sw * 1.1,
            aa,
        ),
        VectorIcon::ArrowUp => stroke_cov(
            seg_union(
                x,
                y,
                &[
                    (0.50, 0.82, 0.50, 0.20),
                    (0.26, 0.44, 0.50, 0.20),
                    (0.50, 0.20, 0.74, 0.44),
                ],
            ),
            sw * 1.1,
            aa,
        ),
        VectorIcon::ArrowDown => stroke_cov(
            seg_union(
                x,
                y,
                &[
                    (0.50, 0.18, 0.50, 0.80),
                    (0.26, 0.56, 0.50, 0.80),
                    (0.50, 0.80, 0.74, 0.56),
                ],
            ),
            sw * 1.1,
            aa,
        ),
        VectorIcon::ChevronLeft => stroke_cov(
            seg_union(x, y, &[(0.64, 0.22, 0.36, 0.50), (0.36, 0.50, 0.64, 0.78)]),
            sw * 1.15,
            aa,
        ),
        VectorIcon::ChevronUp => stroke_cov(
            seg_union(x, y, &[(0.22, 0.64, 0.50, 0.36), (0.50, 0.36, 0.78, 0.64)]),
            sw * 1.15,
            aa,
        ),
        VectorIcon::Refresh => {
            let ring = sd_circle(x, y, 0.50, 0.50, 0.28);
            let gap = (x > 0.54) && (y < 0.46) && (x - 0.50 > (0.50 - y) * 0.4);
            let arc = if gap { 0.0 } else { stroke_cov(ring, sw, aa) };
            let head = seg_union(x, y, &[(0.62, 0.18, 0.78, 0.28), (0.78, 0.28, 0.62, 0.38)]);
            arc.max(stroke_cov(head, sw * 0.95, aa))
        }
        VectorIcon::Copy => {
            let front = sd_rbox(x, y, 0.60, 0.58, 0.22, 0.26, 0.04);
            let back = seg_union(x, y, &[(0.18, 0.66, 0.18, 0.18), (0.18, 0.18, 0.60, 0.18)]);
            stroke_cov(front, sw * 0.95, aa).max(stroke_cov(back, sw * 0.95, aa))
        }
        VectorIcon::Trash => {
            let lid = seg_union(x, y, &[(0.18, 0.28, 0.82, 0.28), (0.38, 0.18, 0.62, 0.18)]);
            let body = sd_poly(
                x,
                y,
                &[(0.24, 0.28), (0.76, 0.28), (0.70, 0.84), (0.30, 0.84)],
            );
            let ribs = seg_union(x, y, &[(0.42, 0.42, 0.42, 0.72), (0.58, 0.42, 0.58, 0.72)]);
            stroke_cov(lid.min(body), sw * 0.95, aa).max(stroke_cov(ribs, sw * 0.8, aa))
        }
        VectorIcon::Edit => {
            let shaft = sd_poly(
                x,
                y,
                &[
                    (0.24, 0.76),
                    (0.28, 0.58),
                    (0.68, 0.18),
                    (0.82, 0.32),
                    (0.42, 0.72),
                ],
            );
            let base = sd_seg(x, y, 0.16, 0.84, 0.84, 0.84);
            stroke_cov(shaft, sw * 0.9, aa).max(stroke_cov(base, sw * 0.85, aa))
        }
        VectorIcon::Filter => {
            let funnel = sd_poly(
                x,
                y,
                &[
                    (0.14, 0.20),
                    (0.86, 0.20),
                    (0.58, 0.52),
                    (0.58, 0.82),
                    (0.42, 0.74),
                    (0.42, 0.52),
                ],
            );
            stroke_cov(funnel, sw * 0.95, aa)
        }
        VectorIcon::Share => {
            let n1 = fill_cov(sd_circle(x, y, 0.74, 0.24, 0.09), aa);
            let n2 = fill_cov(sd_circle(x, y, 0.26, 0.50, 0.09), aa);
            let n3 = fill_cov(sd_circle(x, y, 0.74, 0.76, 0.09), aa);
            let edges = seg_union(x, y, &[(0.32, 0.46, 0.68, 0.28), (0.32, 0.54, 0.68, 0.72)]);
            n1.max(n2).max(n3).max(stroke_cov(edges, sw * 0.9, aa))
        }
        VectorIcon::Download => {
            let arrow = seg_union(
                x,
                y,
                &[
                    (0.50, 0.16, 0.50, 0.64),
                    (0.30, 0.44, 0.50, 0.64),
                    (0.50, 0.64, 0.70, 0.44),
                ],
            );
            let tray = seg_union(
                x,
                y,
                &[
                    (0.18, 0.64, 0.18, 0.82),
                    (0.18, 0.82, 0.82, 0.82),
                    (0.82, 0.82, 0.82, 0.64),
                ],
            );
            stroke_cov(arrow.min(tray), sw, aa)
        }
        VectorIcon::Upload => {
            let arrow = seg_union(
                x,
                y,
                &[
                    (0.50, 0.64, 0.50, 0.16),
                    (0.30, 0.36, 0.50, 0.16),
                    (0.50, 0.16, 0.70, 0.36),
                ],
            );
            let tray = seg_union(
                x,
                y,
                &[
                    (0.18, 0.64, 0.18, 0.82),
                    (0.18, 0.82, 0.82, 0.82),
                    (0.82, 0.82, 0.82, 0.64),
                ],
            );
            stroke_cov(arrow.min(tray), sw, aa)
        }
        VectorIcon::Heart => {
            let l = sd_circle(x, y, 0.34, 0.36, 0.20);
            let r = sd_circle(x, y, 0.66, 0.36, 0.20);
            let tri = sd_poly(x, y, &[(0.16, 0.44), (0.84, 0.44), (0.50, 0.84)]);
            fill_cov(l.min(r).min(tri), aa)
        }
        VectorIcon::Star => {
            let mut pts = [(0.0_f32, 0.0_f32); 10];
            for (i, pt) in pts.iter_mut().enumerate() {
                let r = if i % 2 == 0 { 0.38 } else { 0.17 };
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                *pt = (0.50 + r * a.cos(), 0.52 + r * a.sin());
            }
            fill_cov(sd_poly(x, y, &pts), aa)
        }
        VectorIcon::Info => {
            let ring = stroke_cov(sd_circle(x, y, 0.50, 0.50, 0.36), sw * 0.95, aa);
            let dot = fill_cov(sd_circle(x, y, 0.50, 0.31, 0.05), aa);
            let stem = stroke_cov(sd_seg(x, y, 0.50, 0.44, 0.50, 0.70), sw * 0.95, aa);
            ring.max(dot).max(stem)
        }
        VectorIcon::Eye => eye_cov(x, y, sw, aa),
        VectorIcon::EyeOff => {
            let slash = stroke_cov(sd_seg(x, y, 0.18, 0.82, 0.82, 0.18), sw * 1.1, aa);
            eye_cov(x, y, sw, aa).max(slash)
        }
        VectorIcon::Stop => fill_cov(sd_rbox(x, y, 0.50, 0.50, 0.29, 0.29, 0.06), aa),
        VectorIcon::Pause => {
            let l = sd_rbox(x, y, 0.34, 0.50, 0.09, 0.28, 0.03);
            let r = sd_rbox(x, y, 0.66, 0.50, 0.09, 0.28, 0.03);
            fill_cov(l.min(r), aa)
        }
        VectorIcon::Volume => {
            let speaker = sd_poly(
                x,
                y,
                &[
                    (0.16, 0.40),
                    (0.32, 0.40),
                    (0.50, 0.24),
                    (0.50, 0.76),
                    (0.32, 0.60),
                    (0.16, 0.60),
                ],
            );
            let w1 = sd_circle(x, y, 0.50, 0.50, 0.16);
            let w2 = sd_circle(x, y, 0.50, 0.50, 0.30);
            let wave = if x > 0.54 {
                stroke_cov(w1.min(w2), sw * 0.8, aa)
            } else {
                0.0
            };
            fill_cov(speaker, aa).max(wave)
        }
        VectorIcon::Maximize => stroke_cov(
            seg_union(
                x,
                y,
                &[
                    (0.18, 0.38, 0.18, 0.18),
                    (0.18, 0.18, 0.38, 0.18),
                    (0.62, 0.18, 0.82, 0.18),
                    (0.82, 0.18, 0.82, 0.38),
                    (0.82, 0.62, 0.82, 0.82),
                    (0.82, 0.82, 0.62, 0.82),
                    (0.38, 0.82, 0.18, 0.82),
                    (0.18, 0.82, 0.18, 0.62),
                ],
            ),
            sw,
            aa,
        ),
        VectorIcon::Minimize => stroke_cov(
            seg_union(
                x,
                y,
                &[
                    (0.18, 0.38, 0.38, 0.38),
                    (0.38, 0.38, 0.38, 0.18),
                    (0.62, 0.18, 0.62, 0.38),
                    (0.62, 0.38, 0.82, 0.38),
                    (0.82, 0.62, 0.62, 0.62),
                    (0.62, 0.62, 0.62, 0.82),
                    (0.38, 0.82, 0.38, 0.62),
                    (0.38, 0.62, 0.18, 0.62),
                ],
            ),
            sw,
            aa,
        ),
        VectorIcon::Message => {
            let bubble = sd_rbox(x, y, 0.50, 0.44, 0.34, 0.27, 0.08);
            let tail = seg_union(x, y, &[(0.30, 0.71, 0.24, 0.86), (0.24, 0.86, 0.44, 0.71)]);
            stroke_cov(bubble, sw, aa).max(stroke_cov(tail, sw, aa))
        }
        VectorIcon::Cpu => {
            let body = stroke_cov(sd_rbox(x, y, 0.50, 0.50, 0.24, 0.24, 0.05), sw, aa);
            let core = fill_cov(sd_rbox(x, y, 0.50, 0.50, 0.09, 0.09, 0.02), aa);
            let pins = seg_union(
                x,
                y,
                &[
                    (0.40, 0.10, 0.40, 0.26),
                    (0.60, 0.10, 0.60, 0.26),
                    (0.40, 0.74, 0.40, 0.90),
                    (0.60, 0.74, 0.60, 0.90),
                    (0.10, 0.40, 0.26, 0.40),
                    (0.10, 0.60, 0.26, 0.60),
                    (0.74, 0.40, 0.90, 0.40),
                    (0.74, 0.60, 0.90, 0.60),
                ],
            );
            body.max(core).max(stroke_cov(pins, sw * 0.85, aa))
        }
        VectorIcon::User => {
            let head = stroke_cov(sd_circle(x, y, 0.50, 0.34, 0.16), sw, aa);
            let shoulders = sd_circle(x, y, 0.50, 0.98, 0.34).max(-(0.86 - y));
            head.max(stroke_cov(shoulders, sw, aa))
        }
        VectorIcon::Globe => {
            let ring = stroke_cov(sd_circle(x, y, 0.50, 0.50, 0.34), sw, aa);
            let meridian = stroke_cov(
                (((x - 0.50) / 0.15).powi(2) + ((y - 0.50) / 0.34).powi(2)).sqrt() - 1.0,
                sw * 2.6,
                aa * 2.6,
            );
            let lines = seg_union(x, y, &[(0.17, 0.50, 0.83, 0.50)]);
            ring.max(meridian * 0.9).max(stroke_cov(lines, sw, aa))
        }
        VectorIcon::GitCommit => {
            let ring = stroke_cov(sd_circle(x, y, 0.50, 0.50, 0.16), sw, aa);
            let stems = seg_union(x, y, &[(0.12, 0.50, 0.34, 0.50), (0.66, 0.50, 0.88, 0.50)]);
            ring.max(stroke_cov(stems, sw, aa))
        }
        VectorIcon::GitMerge => {
            let n1 = stroke_cov(sd_circle(x, y, 0.30, 0.24, 0.09), sw, aa);
            let n2 = stroke_cov(sd_circle(x, y, 0.30, 0.76, 0.09), sw, aa);
            let n3 = stroke_cov(sd_circle(x, y, 0.72, 0.68, 0.09), sw, aa);
            let lines = seg_union(
                x,
                y,
                &[
                    (0.30, 0.33, 0.30, 0.67),
                    (0.30, 0.34, 0.54, 0.56),
                    (0.54, 0.56, 0.64, 0.64),
                ],
            );
            n1.max(n2).max(n3).max(stroke_cov(lines, sw, aa))
        }
        VectorIcon::GitDiff => {
            let frame = stroke_cov(sd_rbox(x, y, 0.50, 0.50, 0.34, 0.36, 0.07), sw * 0.85, aa);
            let marks = seg_union(
                x,
                y,
                &[
                    (0.50, 0.26, 0.50, 0.50),
                    (0.38, 0.38, 0.62, 0.38),
                    (0.38, 0.66, 0.62, 0.66),
                ],
            );
            frame.max(stroke_cov(marks, sw * 0.95, aa))
        }
        VectorIcon::CollapseAll => stroke_cov(
            seg_union(
                x,
                y,
                &[
                    (0.28, 0.24, 0.50, 0.44), (0.50, 0.44, 0.72, 0.24),
                    (0.20, 0.50, 0.80, 0.50),
                    (0.28, 0.76, 0.50, 0.56), (0.50, 0.56, 0.72, 0.76),
                ],
            ),
            sw * 0.95,
            aa,
        ),
        VectorIcon::Reveal => {
            let ring = stroke_cov(sd_circle(x, y, 0.50, 0.50, 0.24), sw * 0.9, aa);
            let dot = fill_cov(sd_circle(x, y, 0.50, 0.50, 0.07), aa);
            let ticks = seg_union(
                x,
                y,
                &[
                    (0.50, 0.12, 0.50, 0.26), (0.50, 0.74, 0.50, 0.88),
                    (0.12, 0.50, 0.26, 0.50), (0.74, 0.50, 0.88, 0.50),
                ],
            );
            ring.max(dot).max(stroke_cov(ticks, sw * 0.9, aa))
        }
        VectorIcon::FileCode => {
            let doc = sd_poly(x, y, &[(0.20, 0.14), (0.60, 0.14), (0.80, 0.34), (0.80, 0.86), (0.20, 0.86)]);
            let chevrons = seg_union(
                x,
                y,
                &[
                    (0.44, 0.46, 0.33, 0.58), (0.33, 0.58, 0.44, 0.70),
                    (0.56, 0.46, 0.67, 0.58), (0.67, 0.58, 0.56, 0.70),
                ],
            );
            stroke_cov(doc, sw * 0.9, aa).max(stroke_cov(chevrons, sw * 0.95, aa))
        }
        _ => crate::icon_sys::icons_files::icon_alpha_files(icon, x, y, sw, aa),
    }
}

fn eye_cov(x: f32, y: f32, sw: f32, aa: f32) -> f32 {
    let lid_top = sd_circle(x, y, 0.50, 0.72, 0.44);
    let lid_bot = sd_circle(x, y, 0.50, 0.28, 0.44);
    let outline = stroke_cov(lid_top.max(lid_bot), sw, aa);
    let pupil = fill_cov(sd_circle(x, y, 0.50, 0.50, 0.12), aa);
    outline.max(pupil)
}
