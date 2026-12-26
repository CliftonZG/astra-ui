//! Crisp anti-aliased analytic SDF vector icons cached inside [`crate::GlyphAtlas`].

use crate::atlas::{AtlasRegion, GlyphKey};
use crate::shaper::TextEngine;

/// Reserved [`GlyphKey::font_slot`] used to cache rasterized [`VectorIcon`] bitmaps.
pub const ICON_FONT_SLOT: u8 = 250;

/// Built-in UI iconography rasterized analytically at any DPI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum VectorIcon {
    Folder = 0,
    FolderOpen = 1,
    File = 2,
    Search = 3,
    GitBranch = 4,
    Play = 5,
    Bug = 6,
    Terminal = 7,
    Problems = 8,
    Sparkles = 9,
    Bell = 10,
    Settings = 11,
    Menu = 12,
    Close = 13,
    Plus = 14,
    ChevronRight = 15,
    ChevronDown = 16,
    Grid = 17,
    Layers = 18,
    Sliders = 19,
    Sun = 20,
    Moon = 21,
    Lock = 22,
    Check = 23,
    Home = 24,
    ArrowLeft = 25,
    ArrowRight = 26,
    ArrowUp = 27,
    ArrowDown = 28,
    ChevronLeft = 29,
    ChevronUp = 30,
    Refresh = 31,
    Copy = 32,
    Trash = 33,
    Edit = 34,
    Filter = 35,
    Share = 36,
    Download = 37,
    Upload = 38,
    Heart = 39,
    Star = 40,
    Info = 41,
    Eye = 42,
    EyeOff = 43,
    Pause = 44,
    Volume = 45,
    Maximize = 46,
    Minimize = 47,
    Stop = 48,
    Message = 49,
    Cpu = 50,
    User = 51,
    Globe = 52,
    GitCommit = 53,
    GitMerge = 54,
    GitDiff = 55,
    CollapseAll = 56,
    Reveal = 57,
    FileCode = 58,
    FileMarkdown = 59,
    Cube = 60,
    CodeBrackets = 61,
    NoSign = 62,
    FileTerminal = 63,
    FileImage = 64,
    FileVideo = 65,
    FileLock = 66,
    FolderSpecial = 67,
    Wrench = 68,
}

impl VectorIcon {
    /// Resolves a canonical icon name (kebab-case, snake_case, or lowercase) into a [`VectorIcon`].
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "folder" => Some(Self::Folder),
            "folder-open" | "folder_open" | "folderopen" => Some(Self::FolderOpen),
            "file" => Some(Self::File),
            "search" => Some(Self::Search),
            "git-branch" | "git_branch" | "gitbranch" | "branch" => Some(Self::GitBranch),
            "play" => Some(Self::Play),
            "bug" => Some(Self::Bug),
            "terminal" => Some(Self::Terminal),
            "problems" | "warning" => Some(Self::Problems),
            "sparkles" | "sparkle" => Some(Self::Sparkles),
            "bell" => Some(Self::Bell),
            "settings" | "gear" => Some(Self::Settings),
            "menu" => Some(Self::Menu),
            "close" | "x" => Some(Self::Close),
            "plus" | "add" => Some(Self::Plus),
            "chevron-right" | "chevron_right" | "chevronright" => Some(Self::ChevronRight),
            "chevron-down" | "chevron_down" | "chevrondown" => Some(Self::ChevronDown),
            "grid" => Some(Self::Grid),
            "layers" => Some(Self::Layers),
            "sliders" => Some(Self::Sliders),
            "sun" => Some(Self::Sun),
            "moon" => Some(Self::Moon),
            "lock" => Some(Self::Lock),
            "check" => Some(Self::Check),
            "home" => Some(Self::Home),
            "arrow-left" | "arrow_left" | "arrowleft" => Some(Self::ArrowLeft),
            "arrow-right" | "arrow_right" | "arrowright" => Some(Self::ArrowRight),
            "arrow-up" | "arrow_up" | "arrowup" => Some(Self::ArrowUp),
            "arrow-down" | "arrow_down" | "arrowdown" => Some(Self::ArrowDown),
            "chevron-left" | "chevron_left" | "chevronleft" => Some(Self::ChevronLeft),
            "chevron-up" | "chevron_up" | "chevronup" => Some(Self::ChevronUp),
            "refresh" | "reload" => Some(Self::Refresh),
            "copy" => Some(Self::Copy),
            "trash" | "delete" => Some(Self::Trash),
            "edit" | "pencil" => Some(Self::Edit),
            "filter" => Some(Self::Filter),
            "share" => Some(Self::Share),
            "download" => Some(Self::Download),
            "upload" => Some(Self::Upload),
            "heart" => Some(Self::Heart),
            "star" => Some(Self::Star),
            "info" => Some(Self::Info),
            "eye" => Some(Self::Eye),
            "eye-off" | "eye_off" | "eyeoff" => Some(Self::EyeOff),
            "pause" => Some(Self::Pause),
            "stop" => Some(Self::Stop),
            "message" | "chat" | "message-square" => Some(Self::Message),
            "cpu" | "chip" => Some(Self::Cpu),
            "user" | "person" => Some(Self::User),
            "globe" | "cloud" | "network" => Some(Self::Globe),
            "volume" | "speaker" => Some(Self::Volume),
            "maximize" | "expand" => Some(Self::Maximize),
            "minimize" | "shrink" => Some(Self::Minimize),
            "git-commit" | "git_commit" | "commit" => Some(Self::GitCommit),
            "git-merge" | "git_merge" | "merge" => Some(Self::GitMerge),
            "git-diff" | "git_diff" | "diff" => Some(Self::GitDiff),
            "collapse-all" | "collapse_all" => Some(Self::CollapseAll),
            "reveal" | "locate" | "target" => Some(Self::Reveal),
            "file-code" | "file_code" | "code" => Some(Self::FileCode),
            "file-markdown" | "file_markdown" | "doc-richtext" => Some(Self::FileMarkdown),
            "cube" | "file-rust" | "file_rust" => Some(Self::Cube),
            "code-brackets" | "code_brackets" => Some(Self::CodeBrackets),
            "nosign" | "ignore" => Some(Self::NoSign),
            "file-terminal" | "file_terminal" | "shell" => Some(Self::FileTerminal),
            "file-image" | "file_image" | "photo" => Some(Self::FileImage),
            "file-video" | "file_video" | "film" => Some(Self::FileVideo),
            "file-lock" | "file_lock" => Some(Self::FileLock),
            "folder-special" | "folder_special" => Some(Self::FolderSpecial),
            "wrench" | "build" => Some(Self::Wrench),
            _ => None,
        }
    }
}

impl TextEngine {
    /// Rasterizes `icon` at `size_px` logical pixels and `scale_factor` DPI, caching it in the atlas.
    pub fn rasterize_icon(
        &mut self,
        icon: VectorIcon,
        size_px: f32,
        scale_factor: f32,
    ) -> AtlasRegion {
        let dpi = crate::raster_scale(scale_factor);
        let px = (size_px * dpi).round().clamp(4.0, 256.0) as u32;
        let key = GlyphKey {
            font_slot: ICON_FONT_SLOT,
            glyph_id: icon as u16,
            size_tenths: (px * 10).min(u16::MAX as u32) as u16,
        };
        if let Some(cached) = self.atlas.touch_and_get(&key) {
            return cached;
        }

        let aa = 1.0 / px as f32;
        // Compensate stroke width at small raster sizes so mini-icons stay crisp (>= ~1.9 px).
        let sw = (1.9 / px as f32).clamp(0.082, 0.135);
        let mut mask = vec![0u8; (px * px) as usize];
        for y in 0..px {
            let py = (y as f32 + 0.5) / px as f32;
            for x in 0..px {
                let px_n = (x as f32 + 0.5) / px as f32;
                let alpha = icon_alpha(icon, px_n, py, sw, aa).clamp(0.0, 1.0);
                mask[(y * px + x) as usize] = (alpha * 255.0).round() as u8;
            }
        }

        self.insert_glyph_with_recycle(key, px, px, 0, px as i32, &mask)
    }
}

#[inline]
pub(crate) fn stroke_cov(dist: f32, width: f32, aa: f32) -> f32 {
    ((width * 0.5 + aa * 0.5 - dist.abs()) / aa).clamp(0.0, 1.0)
}

#[inline]
pub(crate) fn fill_cov(dist: f32, aa: f32) -> f32 {
    ((aa * 0.5 - dist) / aa).clamp(0.0, 1.0)
}

#[inline]
pub(crate) fn sd_seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-6)).clamp(0.0, 1.0);
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

#[inline]
pub(crate) fn sd_circle(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r
}

#[inline]
pub(crate) fn sd_rbox(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - hx + r;
    let qy = (py - cy).abs() - hy + r;
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
pub(crate) fn sd_poly(px: f32, py: f32, pts: &[(f32, f32)]) -> f32 {
    let mut min_d = f32::INFINITY;
    let mut inside = false;
    let n = pts.len();
    for i in 0..n {
        let (ax, ay) = pts[i];
        let (bx, by) = pts[(i + 1) % n];
        min_d = min_d.min(sd_seg(px, py, ax, ay, bx, by));
        if ((ay > py) != (by > py)) && (px < (bx - ax) * (py - ay) / (by - ay) + ax) {
            inside = !inside;
        }
    }
    if inside {
        -min_d
    } else {
        min_d
    }
}

pub(crate) fn seg_union(px: f32, py: f32, segs: &[(f32, f32, f32, f32)]) -> f32 {
    segs.iter()
        .map(|&(ax, ay, bx, by)| sd_seg(px, py, ax, ay, bx, by))
        .fold(f32::INFINITY, f32::min)
}

fn icon_alpha(icon: VectorIcon, x: f32, y: f32, sw: f32, aa: f32) -> f32 {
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
