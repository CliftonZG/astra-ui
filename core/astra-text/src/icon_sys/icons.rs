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

mod coverage;
use coverage::icon_alpha;
