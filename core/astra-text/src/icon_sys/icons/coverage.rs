use super::*;

pub(super) fn icon_alpha(icon: VectorIcon, x: f32, y: f32, sw: f32, aa: f32) -> f32 {
    match icon {
        VectorIcon::Folder => {
            let tab = sd_rbox(x, y, 0.27, 0.28, 0.16, 0.08, 0.04);
            let body = sd_rbox(x, y, 0.50, 0.55, 0.39, 0.25, 0.07);
            fill_cov(tab.min(body), aa)
        }
        VectorIcon::FolderOpen => {
            let back_tab = sd_rbox(x, y, 0.26, 0.28, 0.15, 0.08, 0.04);
            let back = sd_rbox(x, y, 0.48, 0.47, 0.37, 0.20, 0.06);
            let flap = sd_poly(
                x,
                y,
                &[(0.18, 0.47), (0.90, 0.47), (0.81, 0.80), (0.10, 0.80)],
            );
            fill_cov(back_tab.min(back), aa)
                .mul_add(0.45, fill_cov(flap, aa) * 0.95)
                .clamp(0.0, 1.0)
        }
        VectorIcon::File => {
            let d = sd_poly(
                x,
                y,
                &[
                    (0.20, 0.12),
                    (0.58, 0.12),
                    (0.80, 0.34),
                    (0.80, 0.88),
                    (0.20, 0.88),
                ],
            );
            let body = fill_cov(d, aa);
            let lines = seg_union(
                x,
                y,
                &[
                    (0.32, 0.48, 0.68, 0.48),
                    (0.32, 0.61, 0.68, 0.61),
                    (0.32, 0.74, 0.56, 0.74),
                ],
            );
            let cut = stroke_cov(lines, sw * 0.72, aa);
            (body * (1.0 - cut * 0.85)).clamp(0.0, 1.0)
        }
        VectorIcon::Search => {
            let c = stroke_cov(sd_circle(x, y, 0.43, 0.43, 0.24), sw, aa);
            let h = stroke_cov(sd_seg(x, y, 0.61, 0.61, 0.84, 0.84), sw * 1.1, aa);
            c.max(h)
        }
        VectorIcon::GitBranch => {
            let n1 = stroke_cov(sd_circle(x, y, 0.30, 0.24, 0.09), sw, aa);
            let n2 = stroke_cov(sd_circle(x, y, 0.30, 0.76, 0.09), sw, aa);
            let n3 = stroke_cov(sd_circle(x, y, 0.72, 0.34, 0.09), sw, aa);
            let lines = seg_union(
                x,
                y,
                &[
                    (0.30, 0.33, 0.30, 0.67),
                    (0.72, 0.43, 0.72, 0.56),
                    (0.72, 0.56, 0.30, 0.56),
                ],
            );
            n1.max(n2).max(n3).max(stroke_cov(lines, sw, aa))
        }
        VectorIcon::Play => {
            let d = sd_poly(x, y, &[(0.28, 0.18), (0.80, 0.50), (0.28, 0.82)]);
            fill_cov(d, aa)
        }
        VectorIcon::Bug => {
            let body = stroke_cov(sd_rbox(x, y, 0.50, 0.56, 0.19, 0.24, 0.19), sw, aa);
            let head = fill_cov(sd_circle(x, y, 0.50, 0.27, 0.09), aa);
            let legs = seg_union(
                x,
                y,
                &[
                    (0.31, 0.46, 0.15, 0.38),
                    (0.69, 0.46, 0.85, 0.38),
                    (0.30, 0.58, 0.14, 0.58),
                    (0.70, 0.58, 0.86, 0.58),
                    (0.32, 0.71, 0.16, 0.79),
                    (0.68, 0.71, 0.84, 0.79),
                ],
            );
            body.max(head).max(stroke_cov(legs, sw * 0.8, aa))
        }
        VectorIcon::Terminal => {
            let lines = seg_union(
                x,
                y,
                &[
                    (0.18, 0.28, 0.42, 0.50),
                    (0.42, 0.50, 0.18, 0.72),
                    (0.48, 0.72, 0.82, 0.72),
                ],
            );
            stroke_cov(lines, sw * 1.1, aa)
        }
        VectorIcon::Problems => {
            let tri = sd_poly(x, y, &[(0.50, 0.14), (0.88, 0.82), (0.12, 0.82)]);
            let stem = stroke_cov(sd_seg(x, y, 0.50, 0.38, 0.50, 0.58), sw * 0.9, aa);
            let dot = fill_cov(sd_circle(x, y, 0.50, 0.70, 0.045), aa);
            stroke_cov(tri, sw, aa).max(stem).max(dot)
        }
        VectorIcon::Sparkles => {
            let main_star = sd_poly(
                x,
                y,
                &[
                    (0.46, 0.14),
                    (0.54, 0.42),
                    (0.82, 0.50),
                    (0.54, 0.58),
                    (0.46, 0.86),
                    (0.38, 0.58),
                    (0.10, 0.50),
                    (0.38, 0.42),
                ],
            );
            let mini = sd_poly(
                x,
                y,
                &[
                    (0.78, 0.14),
                    (0.82, 0.24),
                    (0.92, 0.28),
                    (0.82, 0.32),
                    (0.78, 0.42),
                    (0.74, 0.32),
                    (0.64, 0.28),
                    (0.74, 0.24),
                ],
            );
            fill_cov(main_star, aa).max(fill_cov(mini, aa))
        }
        VectorIcon::Bell => {
            let dome = stroke_cov(sd_rbox(x, y, 0.50, 0.46, 0.22, 0.24, 0.18), sw, aa);
            let brim = stroke_cov(sd_seg(x, y, 0.20, 0.68, 0.80, 0.68), sw, aa);
            let clapper = fill_cov(sd_circle(x, y, 0.50, 0.80, 0.065), aa);
            dome.max(brim).max(clapper)
        }
        VectorIcon::Settings => {
            let ring = stroke_cov(sd_circle(x, y, 0.50, 0.50, 0.22), sw * 1.15, aa);
            let mut teeth = 0.0_f32;
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (s, c) = a.sin_cos();
                teeth = teeth.max(stroke_cov(
                    sd_seg(
                        x,
                        y,
                        0.50 + c * 0.26,
                        0.50 + s * 0.26,
                        0.50 + c * 0.38,
                        0.50 + s * 0.38,
                    ),
                    sw * 1.2,
                    aa,
                ));
            }
            ring.max(teeth)
        }
        VectorIcon::Menu => stroke_cov(
            seg_union(
                x,
                y,
                &[
                    (0.18, 0.28, 0.82, 0.28),
                    (0.18, 0.50, 0.82, 0.50),
                    (0.18, 0.72, 0.82, 0.72),
                ],
            ),
            sw * 1.1,
            aa,
        ),
        VectorIcon::Close => stroke_cov(
            seg_union(x, y, &[(0.24, 0.24, 0.76, 0.76), (0.76, 0.24, 0.24, 0.76)]),
            sw * 1.1,
            aa,
        ),
        VectorIcon::Plus => stroke_cov(
            seg_union(x, y, &[(0.50, 0.20, 0.50, 0.80), (0.20, 0.50, 0.80, 0.50)]),
            sw * 1.1,
            aa,
        ),
        VectorIcon::ChevronRight => stroke_cov(
            seg_union(x, y, &[(0.36, 0.22, 0.64, 0.50), (0.64, 0.50, 0.36, 0.78)]),
            sw * 1.15,
            aa,
        ),
        VectorIcon::ChevronDown => stroke_cov(
            seg_union(x, y, &[(0.22, 0.36, 0.50, 0.64), (0.50, 0.64, 0.78, 0.36)]),
            sw * 1.15,
            aa,
        ),
        VectorIcon::Grid => {
            let b1 = sd_rbox(x, y, 0.32, 0.32, 0.14, 0.14, 0.04);
            let b2 = sd_rbox(x, y, 0.68, 0.32, 0.14, 0.14, 0.04);
            let b3 = sd_rbox(x, y, 0.32, 0.68, 0.14, 0.14, 0.04);
            let b4 = sd_rbox(x, y, 0.68, 0.68, 0.14, 0.14, 0.04);
            stroke_cov(b1.min(b2).min(b3).min(b4), sw * 0.9, aa)
        }
        VectorIcon::Layers => {
            let top = sd_poly(
                x,
                y,
                &[(0.50, 0.18), (0.86, 0.36), (0.50, 0.54), (0.14, 0.36)],
            );
            let mid = seg_union(x, y, &[(0.14, 0.52, 0.50, 0.70), (0.50, 0.70, 0.86, 0.52)]);
            let bot = seg_union(x, y, &[(0.14, 0.68, 0.50, 0.86), (0.50, 0.86, 0.86, 0.68)]);
            stroke_cov(top.min(mid).min(bot), sw * 0.9, aa)
        }
        VectorIcon::Sliders => {
            let tracks = seg_union(
                x,
                y,
                &[
                    (0.16, 0.30, 0.84, 0.30),
                    (0.16, 0.50, 0.84, 0.50),
                    (0.16, 0.70, 0.84, 0.70),
                ],
            );
            let k1 = fill_cov(sd_circle(x, y, 0.34, 0.30, 0.085), aa);
            let k2 = fill_cov(sd_circle(x, y, 0.68, 0.50, 0.085), aa);
            let k3 = fill_cov(sd_circle(x, y, 0.42, 0.70, 0.085), aa);
            stroke_cov(tracks, sw * 0.8, aa).max(k1).max(k2).max(k3)
        }
        VectorIcon::Sun => {
            let core = fill_cov(sd_circle(x, y, 0.50, 0.50, 0.18), aa);
            let mut rays = 0.0_f32;
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (s, c) = a.sin_cos();
                rays = rays.max(stroke_cov(
                    sd_seg(
                        x,
                        y,
                        0.50 + c * 0.27,
                        0.50 + s * 0.27,
                        0.50 + c * 0.40,
                        0.50 + s * 0.40,
                    ),
                    sw * 0.9,
                    aa,
                ));
            }
            core.max(rays)
        }
        VectorIcon::Moon => {
            let outer = sd_circle(x, y, 0.48, 0.50, 0.30);
            let cut = sd_circle(x, y, 0.62, 0.40, 0.26);
            fill_cov(outer.max(-cut), aa)
        }
        VectorIcon::Lock => {
            let body = stroke_cov(sd_rbox(x, y, 0.50, 0.64, 0.26, 0.20, 0.05), sw, aa);
            let shackle = stroke_cov(sd_rbox(x, y, 0.50, 0.34, 0.15, 0.16, 0.14), sw, aa);
            let clip_shackle = if y <= 0.46 { shackle } else { 0.0 };
            body.max(clip_shackle)
        }
        VectorIcon::Check => stroke_cov(
            seg_union(x, y, &[(0.18, 0.52, 0.40, 0.74), (0.40, 0.74, 0.84, 0.26)]),
            sw * 1.25,
            aa,
        ),
        other => crate::icons_extra::icon_alpha_extra(other, x, y, sw, aa),
    }
}
