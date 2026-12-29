//! Interactive CPU / Memory Flamegraph (Icicle / Stack-Sample Profiler) with Zoom & Search.

use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};

/// Row height for each call-stack depth level.
pub const FLAME_ROW_H: f32 = 22.0;
/// Top header height in pixels.
pub const FLAME_HEADER_H: f32 = 24.0;

/// One aggregated stack frame in a flamegraph.
#[derive(Debug, Clone, PartialEq)]
pub struct FlameFrame {
    pub id: u64,
    pub label: String,
    pub module: String,
    pub depth: usize,
    /// Horizontal offset in `[0.0, 1.0]` of total profile time.
    pub start_pct: f32,
    /// Horizontal span in `[0.0, 1.0]` of total profile time.
    pub width_pct: f32,
    pub self_ms: f64,
    pub total_ms: f64,
}

/// Stateful CPU/memory flamegraph model supporting zoom-to-frame and search highlight.
#[derive(Debug, Clone)]
pub struct FlamegraphState {
    pub title: String,
    pub frames: Vec<FlameFrame>,
    pub selected_frame: Option<u64>,
    pub zoom_root: Option<u64>,
    pub search_query: String,
}

impl FlamegraphState {
    #[must_use]
    pub fn new(title: impl Into<String>, frames: Vec<FlameFrame>) -> Self {
        Self {
            title: title.into(),
            frames,
            selected_frame: None,
            zoom_root: None,
            search_query: String::new(),
        }
    }

    /// Returns visible frames normalized to `(frame, norm_start, norm_width)` in `[0.0, 1.0]`.
    #[must_use]
    pub fn visible_frames(&self) -> Vec<(&FlameFrame, f32, f32)> {
        let (z_start, z_width, z_depth) = self
            .zoom_root
            .and_then(|id| self.frames.iter().find(|f| f.id == id))
            .map(|f| (f.start_pct, f.width_pct.max(0.001), f.depth))
            .unwrap_or((0.0, 1.0, 0));
        let z_end = z_start + z_width;

        self.frames
            .iter()
            .filter_map(|f| {
                if f.depth < z_depth {
                    return None;
                }
                let f_end = f.start_pct + f.width_pct;
                if f_end <= z_start || f.start_pct >= z_end {
                    return None;
                }
                let clamped_s = f.start_pct.max(z_start);
                let clamped_e = f_end.min(z_end);
                let ns = (clamped_s - z_start) / z_width;
                let nw = (clamped_e - clamped_s) / z_width;
                Some((f, ns, nw))
            })
            .collect()
    }

    pub fn reset_zoom(&mut self) {
        self.zoom_root = None;
    }
}

fn flame_color(module: &str, matched: bool) -> Color {
    if matched {
        return Color::rgba(0.92, 0.24, 0.82, 0.96);
    }
    let hash: u32 = module.bytes().fold(23_u32, |acc, b| acc.wrapping_mul(37).wrapping_add(b as u32));
    match hash % 5 {
        0 => Color::rgba(0.92, 0.42, 0.18, 0.92),
        1 => Color::rgba(0.96, 0.58, 0.16, 0.92),
        2 => Color::rgba(0.86, 0.30, 0.22, 0.92),
        3 => Color::rgba(0.94, 0.70, 0.22, 0.92),
        _ => Color::rgba(0.82, 0.46, 0.24, 0.92),
    }
}

/// Hit-tests `(x, y)` inside `rect` to find the clicked flamegraph frame ID.
#[must_use]
pub fn hit_test_flamegraph(state: &FlamegraphState, x: f32, y: f32, rect: Rect) -> Option<u64> {
    if y < FLAME_HEADER_H {
        return None;
    }
    let pad_x = 10.0;
    let plot_w = (rect.width - pad_x * 2.0).max(40.0);
    if x < pad_x || x > pad_x + plot_w {
        return None;
    }
    let norm_x = (x - pad_x) / plot_w;
    let min_depth = state
        .zoom_root
        .and_then(|id| state.frames.iter().find(|f| f.id == id))
        .map(|f| f.depth)
        .unwrap_or(0);
    let target_depth = min_depth + ((y - FLAME_HEADER_H) / FLAME_ROW_H).floor() as usize;

    state
        .visible_frames()
        .into_iter()
        .find(|(f, ns, nw)| f.depth == target_depth && norm_x >= *ns && norm_x <= *ns + *nw)
        .map(|(f, _, _)| f.id)
}

/// Paints the top-down icicle flamegraph onto `ctx`.
pub fn paint_flamegraph(ctx: &mut DrawCtx<'_>, state: &FlamegraphState, _theme: &ThemeTokens) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.06, 0.07, 0.10, 1.0), 8.0);

    let pad_x = 10.0;
    let plot_w = (w - pad_x * 2.0).max(40.0);
    let q = state.search_query.trim().to_ascii_lowercase();
    let min_depth = state
        .zoom_root
        .and_then(|id| state.frames.iter().find(|f| f.id == id))
        .map(|f| f.depth)
        .unwrap_or(0);

    let header = match state.selected_frame.and_then(|id| state.frames.iter().find(|f| f.id == id)) {
        Some(f) => format!(
            "{}  |  {} ({}) — total {:.2}ms (self {:.2}ms)",
            state.title, f.label, f.module, f.total_ms, f.self_ms
        ),
        None => format!("{}  (click any frame to zoom)", state.title),
    };
    ctx.text(pad_x, 5.0, plot_w, 16.0, header, 11.0, Color::rgba(0.90, 0.92, 0.96, 1.0));

    for (frame, ns, nw) in state.visible_frames() {
        let rel_depth = frame.depth.saturating_sub(min_depth);
        let y = FLAME_HEADER_H + rel_depth as f32 * FLAME_ROW_H;
        if y + FLAME_ROW_H > h {
            continue;
        }
        let fx = pad_x + ns * plot_w;
        let fw = (nw * plot_w - 1.5).max(4.0);
        let matched = !q.is_empty()
            && (frame.label.to_ascii_lowercase().contains(&q)
                || frame.module.to_ascii_lowercase().contains(&q));
        let col = flame_color(&frame.module, matched);
        ctx.rounded_rect(fx, y + 1.0, fw, FLAME_ROW_H - 2.5, 3.0, col);
        if state.selected_frame == Some(frame.id) {
            ctx.line(fx, y + 1.0, fx + fw, y + 1.0, 2.0, Color::WHITE);
        }
        if fw > 46.0 {
            ctx.text(
                fx + 4.0,
                y + 4.0,
                fw - 8.0,
                14.0,
                format!("{} ({:.1}ms)", frame.label, frame.total_ms),
                10.0,
                Color::rgba(0.08, 0.08, 0.10, 1.0),
            );
        }
    }
}
