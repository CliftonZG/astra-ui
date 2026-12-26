//! Rich filled file-type and special-folder analytic SDF icons matching macOS SF Symbols.

use crate::icons::{fill_cov, sd_circle, sd_poly, sd_rbox, sd_seg, seg_union, stroke_cov, VectorIcon};

pub(crate) fn icon_alpha_files(icon: VectorIcon, x: f32, y: f32, sw: f32, aa: f32) -> f32 {
    match icon {
        VectorIcon::FileMarkdown => file_markdown(x, y, sw, aa),
        VectorIcon::Cube => cube_filled(x, y, sw, aa),
        VectorIcon::CodeBrackets => code_brackets(x, y, sw, aa),
        VectorIcon::NoSign => no_sign(x, y, sw, aa),
        VectorIcon::FileTerminal => file_terminal(x, y, sw, aa),
        VectorIcon::FileImage => file_image(x, y, aa),
        VectorIcon::FileVideo => file_video(x, y, aa),
        VectorIcon::FileLock => file_lock(x, y, sw, aa),
        VectorIcon::FolderSpecial => folder_special(x, y, aa),
        VectorIcon::Wrench => wrench(x, y, sw, aa),
        _ => 0.0,
    }
}

fn file_markdown(x: f32, y: f32, sw: f32, aa: f32) -> f32 {
    let body = fill_cov(sd_rbox(x, y, 0.50, 0.50, 0.32, 0.38, 0.08), aa);
    let m_stroke = seg_union(
        x,
        y,
        &[
            (0.30, 0.54, 0.30, 0.28),
            (0.30, 0.28, 0.42, 0.43),
            (0.42, 0.43, 0.54, 0.28),
            (0.54, 0.28, 0.54, 0.54),
        ],
    );
    let lines = seg_union(
        x,
        y,
        &[(0.30, 0.67, 0.70, 0.67), (0.30, 0.77, 0.58, 0.77)],
    );
    let cutout = stroke_cov(m_stroke, sw * 0.78, aa).max(stroke_cov(lines, sw * 0.72, aa));
    (body * (1.0 - cutout * 0.88)).clamp(0.0, 1.0)
}

fn cube_filled(x: f32, y: f32, sw: f32, aa: f32) -> f32 {
    let hex = sd_poly(
        x,
        y,
        &[
            (0.50, 0.11),
            (0.85, 0.30),
            (0.85, 0.70),
            (0.50, 0.89),
            (0.15, 0.70),
            (0.15, 0.30),
        ],
    );
    let body = fill_cov(hex, aa);
    let seams = seg_union(
        x,
        y,
        &[
            (0.16, 0.31, 0.50, 0.50),
            (0.84, 0.31, 0.50, 0.50),
            (0.50, 0.50, 0.50, 0.88),
        ],
    );
    let cut = stroke_cov(seams, sw * 0.72, aa);
    (body * (1.0 - cut * 0.82)).clamp(0.0, 1.0)
}

fn code_brackets(x: f32, y: f32, sw: f32, aa: f32) -> f32 {
    let segs = seg_union(
        x,
        y,
        &[
            (0.32, 0.27, 0.13, 0.50),
            (0.13, 0.50, 0.32, 0.73),
            (0.68, 0.27, 0.87, 0.50),
            (0.87, 0.50, 0.68, 0.73),
            (0.57, 0.22, 0.43, 0.78),
        ],
    );
    stroke_cov(segs, sw * 1.05, aa)
}

fn no_sign(x: f32, y: f32, sw: f32, aa: f32) -> f32 {
    let ring = stroke_cov(sd_circle(x, y, 0.50, 0.50, 0.34), sw * 1.05, aa);
    let slash = stroke_cov(sd_seg(x, y, 0.27, 0.27, 0.73, 0.73), sw * 1.05, aa);
    ring.max(slash)
}

fn file_terminal(x: f32, y: f32, sw: f32, aa: f32) -> f32 {
    let body = fill_cov(sd_rbox(x, y, 0.50, 0.50, 0.39, 0.31, 0.09), aa);
    let prompt = seg_union(
        x,
        y,
        &[
            (0.26, 0.37, 0.41, 0.50),
            (0.41, 0.50, 0.26, 0.63),
            (0.48, 0.63, 0.72, 0.63),
        ],
    );
    let cut = stroke_cov(prompt, sw * 0.88, aa);
    (body * (1.0 - cut * 0.92)).clamp(0.0, 1.0)
}

fn file_image(x: f32, y: f32, aa: f32) -> f32 {
    let body = fill_cov(sd_rbox(x, y, 0.50, 0.50, 0.38, 0.32, 0.08), aa);
    let sun = fill_cov(sd_circle(x, y, 0.34, 0.37, 0.075), aa);
    let mtn = fill_cov(
        sd_poly(x, y, &[(0.20, 0.74), (0.45, 0.46), (0.60, 0.61), (0.71, 0.50), (0.82, 0.74)]),
        aa,
    );
    (body * (1.0 - sun.max(mtn) * 0.85)).clamp(0.0, 1.0)
}

fn file_video(x: f32, y: f32, aa: f32) -> f32 {
    let body = fill_cov(sd_rbox(x, y, 0.50, 0.50, 0.39, 0.31, 0.08), aa);
    let play = fill_cov(sd_poly(x, y, &[(0.42, 0.34), (0.66, 0.50), (0.42, 0.66)]), aa);
    let holes = sd_rbox(x, y, 0.20, 0.33, 0.04, 0.04, 0.01)
        .min(sd_rbox(x, y, 0.20, 0.50, 0.04, 0.04, 0.01))
        .min(sd_rbox(x, y, 0.20, 0.67, 0.04, 0.04, 0.01))
        .min(sd_rbox(x, y, 0.80, 0.33, 0.04, 0.04, 0.01))
        .min(sd_rbox(x, y, 0.80, 0.50, 0.04, 0.04, 0.01))
        .min(sd_rbox(x, y, 0.80, 0.67, 0.04, 0.04, 0.01));
    let cut = play.max(fill_cov(holes, aa));
    (body * (1.0 - cut * 0.88)).clamp(0.0, 1.0)
}

fn file_lock(x: f32, y: f32, sw: f32, aa: f32) -> f32 {
    let doc = sd_poly(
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
    let body = fill_cov(doc, aa);
    let shackle = stroke_cov(sd_circle(x, y, 0.50, 0.50, 0.10), sw * 0.72, aa)
        * if y <= 0.54 { 1.0 } else { 0.0 };
    let lock_body = fill_cov(sd_rbox(x, y, 0.50, 0.65, 0.15, 0.11, 0.03), aa);
    let cut = shackle.max(lock_body);
    (body * (1.0 - cut * 0.88)).clamp(0.0, 1.0)
}

fn folder_special(x: f32, y: f32, aa: f32) -> f32 {
    let tab = sd_rbox(x, y, 0.27, 0.28, 0.16, 0.08, 0.04);
    let body = sd_rbox(x, y, 0.50, 0.55, 0.39, 0.25, 0.07);
    let folder = fill_cov(tab.min(body), aa);
    let dx = (x - 0.66).abs();
    let dy = (y - 0.56).abs();
    let star = fill_cov((dx + dy) * 0.75 - 0.12 + dx.min(dy) * 0.85, aa);
    (folder * (1.0 - star * 0.9)).clamp(0.0, 1.0)
}

fn wrench(x: f32, y: f32, sw: f32, aa: f32) -> f32 {
    let shaft = stroke_cov(sd_seg(x, y, 0.22, 0.78, 0.60, 0.40), sw * 1.35, aa);
    let head = fill_cov(sd_circle(x, y, 0.68, 0.32, 0.19), aa);
    let notch = fill_cov(
        sd_poly(x, y, &[(0.66, 0.28), (0.86, 0.14), (0.88, 0.30), (0.72, 0.36)]),
        aa,
    );
    shaft.max((head * (1.0 - notch)).clamp(0.0, 1.0))
}
