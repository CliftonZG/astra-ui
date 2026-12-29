//! Request Timing Waterfall (DNS -> TCP -> TLS -> TTFB -> Content Download).

use crate::ui_widgets::draw_ctx::DrawCtx;
use crate::ui_widgets::network_workbench::request::HttpMethod;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};

/// Header height of the network timing waterfall canvas.
pub const NET_HEADER_H: f32 = 24.0;
/// Row height for each captured network request.
pub const NET_ROW_H: f32 = 24.0;
/// Left request-path label gutter width.
pub const NET_LABEL_W: f32 = 210.0;

/// Phased latency breakdown of one network request.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimingBreakdown {
    pub dns_ms: f64,
    pub tcp_ms: f64,
    pub tls_ms: f64,
    pub ttfb_ms: f64,
    pub download_ms: f64,
}

impl TimingBreakdown {
    #[must_use]
    pub fn total_ms(&self) -> f64 {
        (self.dns_ms + self.tcp_ms + self.tls_ms + self.ttfb_ms + self.download_ms).max(0.1)
    }

    #[must_use]
    pub fn phases(&self) -> [(&'static str, f64, Color); 5] {
        [
            ("DNS", self.dns_ms, Color::rgba(0.24, 0.72, 0.74, 0.92)),
            ("TCP", self.tcp_ms, Color::rgba(0.92, 0.64, 0.22, 0.92)),
            ("TLS", self.tls_ms, Color::rgba(0.64, 0.38, 0.90, 0.92)),
            ("TTFB", self.ttfb_ms, Color::rgba(0.20, 0.76, 0.46, 0.92)),
            ("DL", self.download_ms, Color::rgba(0.26, 0.56, 0.94, 0.92)),
        ]
    }
}

/// One captured network request in the timing waterfall.
#[derive(Debug, Clone, PartialEq)]
pub struct NetworkEntry {
    pub id: u64,
    pub method: HttpMethod,
    pub path: String,
    pub status_code: u16,
    pub start_offset_ms: f64,
    pub timing: TimingBreakdown,
    pub payload: Vec<u8>,
}

/// Stateful captured network waterfall model.
#[derive(Debug, Clone)]
pub struct NetworkWaterfallState {
    pub entries: Vec<NetworkEntry>,
    pub selected_entry: Option<u64>,
}

impl NetworkWaterfallState {
    #[must_use]
    pub fn new(entries: Vec<NetworkEntry>) -> Self {
        let first = entries.first().map(|e| e.id);
        Self { entries, selected_entry: first }
    }

    #[must_use]
    pub fn total_window_ms(&self) -> f64 {
        self.entries
            .iter()
            .map(|e| e.start_offset_ms + e.timing.total_ms())
            .fold(0.0_f64, f64::max)
            .max(10.0)
    }

    #[must_use]
    pub fn selected_entry_ref(&self) -> Option<&NetworkEntry> {
        let id = self.selected_entry?;
        self.entries.iter().find(|e| e.id == id)
    }
}

/// Hit-tests `y` inside `rect` to find the clicked network entry ID.
#[must_use]
pub fn hit_test_network_row(state: &NetworkWaterfallState, y: f32, _rect: Rect) -> Option<u64> {
    if y < NET_HEADER_H {
        return None;
    }
    let row = ((y - NET_HEADER_H) / NET_ROW_H).floor() as usize;
    state.entries.get(row).map(|e| e.id)
}

/// Paints the phased DNS/TCP/TLS/TTFB/Download timing waterfall onto `ctx`.
pub fn paint_timing_waterfall(
    ctx: &mut DrawCtx<'_>,
    state: &NetworkWaterfallState,
    _theme: &ThemeTokens,
) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.06, 0.07, 0.10, 1.0), 8.0);

    let total_ms = state.total_window_ms();
    let plot_w = (w - NET_LABEL_W - 14.0).max(60.0);

    ctx.rounded_rect(0.0, 0.0, w, NET_HEADER_H, 0.0, Color::rgba(0.11, 0.13, 0.18, 1.0));
    ctx.text(8.0, 5.0, NET_LABEL_W - 12.0, 16.0, "Network Timing Waterfall", 11.0, Color::rgba(0.88, 0.91, 0.96, 1.0));
    ctx.text(NET_LABEL_W + 4.0, 5.0, plot_w, 16.0, "DNS(cyan)  TCP(amber)  TLS(violet)  TTFB(green)  DL(blue)", 10.0, Color::rgba(0.66, 0.70, 0.78, 1.0));

    for (i, entry) in state.entries.iter().enumerate() {
        let y = NET_HEADER_H + i as f32 * NET_ROW_H;
        if y + NET_ROW_H > h {
            break;
        }
        if state.selected_entry == Some(entry.id) {
            ctx.rounded_rect(2.0, y + 1.0, w - 4.0, NET_ROW_H - 2.0, 4.0, Color::rgba(0.22, 0.34, 0.54, 0.45));
        }
        let label = format!("{} {} ({})", entry.method.label(), entry.path, entry.status_code);
        ctx.text(8.0, y + 5.0, NET_LABEL_W - 12.0, 15.0, label, 10.5, Color::rgba(0.88, 0.90, 0.95, 1.0));

        let mut cursor_x = NET_LABEL_W + (entry.start_offset_ms / total_ms) as f32 * plot_w;
        for (_, dur, col) in entry.timing.phases() {
            if dur <= 0.0 {
                continue;
            }
            let seg_w = ((dur / total_ms) as f32 * plot_w).max(3.0);
            ctx.rounded_rect(cursor_x, y + 5.0, seg_w, NET_ROW_H - 10.0, 2.0, col);
            cursor_x += seg_w;
        }
        ctx.text(cursor_x + 4.0, y + 5.0, 56.0, 14.0, format!("{:.0}ms", entry.timing.total_ms()), 9.5, Color::rgba(0.72, 0.76, 0.84, 1.0));
    }
}
