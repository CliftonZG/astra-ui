//! Distributed Trace Waterfall (OpenTelemetry / Jaeger / Datadog APM) with critical-path detection.

use crate::ui::{container, vstack};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// Row height for each span in the trace waterfall.
pub const TRACE_ROW_H: f32 = 24.0;
/// Top time-ruler height in pixels.
pub const TRACE_RULER_H: f32 = 24.0;
/// Left service/operation label gutter width.
pub const TRACE_LABEL_W: f32 = 210.0;

/// Health status of a distributed trace span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanStatus {
    Ok,
    Slow,
    Error,
}

/// One OpenTelemetry-style span in a distributed trace.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceSpan {
    pub id: u64,
    pub parent_id: Option<u64>,
    pub service: String,
    pub operation: String,
    pub start_ms: f64,
    pub duration_ms: f64,
    pub status: SpanStatus,
    pub tags: Vec<(String, String)>,
}

impl TraceSpan {
    #[must_use]
    pub fn end_ms(&self) -> f64 {
        self.start_ms + self.duration_ms.max(0.0)
    }
}

/// Stateful distributed trace waterfall model.
#[derive(Debug, Clone)]
pub struct TraceWaterfallState {
    pub trace_id: String,
    pub spans: Vec<TraceSpan>,
    pub selected_span: Option<u64>,
    pub highlight_critical_path: bool,
}

impl TraceWaterfallState {
    #[must_use]
    pub fn new(trace_id: impl Into<String>, spans: Vec<TraceSpan>) -> Self {
        let first = spans.first().map(|s| s.id);
        Self {
            trace_id: trace_id.into(),
            spans,
            selected_span: first,
            highlight_critical_path: true,
        }
    }

    #[must_use]
    pub fn total_duration_ms(&self) -> f64 {
        self.spans
            .iter()
            .map(TraceSpan::end_ms)
            .fold(0.0_f64, f64::max)
            .max(1.0)
    }

    #[must_use]
    pub fn span_depth(&self, id: u64) -> usize {
        let mut depth = 0;
        let mut cur = self.spans.iter().find(|s| s.id == id).and_then(|s| s.parent_id);
        while let Some(pid) = cur {
            depth += 1;
            if depth > 16 {
                break;
            }
            cur = self.spans.iter().find(|s| s.id == pid).and_then(|s| s.parent_id);
        }
        depth
    }

    /// Computes the chain of span IDs contributing to the latest-finishing critical path.
    #[must_use]
    pub fn critical_path_ids(&self) -> Vec<u64> {
        let has_children = |id: u64| self.spans.iter().any(|s| s.parent_id == Some(id));
        let Some(mut cur) = self
            .spans
            .iter()
            .filter(|s| !has_children(s.id))
            .max_by(|a, b| a.end_ms().total_cmp(&b.end_ms()))
            .or_else(|| self.spans.iter().max_by(|a, b| a.end_ms().total_cmp(&b.end_ms())))
            .map(|s| s.id)
        else {
            return Vec::new();
        };
        let mut chain = vec![cur];
        while let Some(pid) = self.spans.iter().find(|s| s.id == cur).and_then(|s| s.parent_id) {
            if chain.contains(&pid) {
                break;
            }
            chain.push(pid);
            cur = pid;
        }
        chain.reverse();
        chain
    }

    #[must_use]
    pub fn selected_span_ref(&self) -> Option<&TraceSpan> {
        let id = self.selected_span?;
        self.spans.iter().find(|s| s.id == id)
    }
}

fn service_color(service: &str, status: SpanStatus) -> Color {
    if status == SpanStatus::Error {
        return Color::rgba(0.92, 0.28, 0.34, 0.92);
    }
    let hash: u32 = service.bytes().fold(17_u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    match hash % 5 {
        0 => Color::rgba(0.24, 0.56, 0.92, 0.90),
        1 => Color::rgba(0.20, 0.74, 0.56, 0.90),
        2 => Color::rgba(0.62, 0.42, 0.92, 0.90),
        3 => Color::rgba(0.90, 0.62, 0.24, 0.90),
        _ => Color::rgba(0.24, 0.74, 0.84, 0.90),
    }
}

/// Hit-tests a pointer `y` coordinate inside `rect` to find the clicked span ID.
#[must_use]
pub fn hit_test_trace_row(state: &TraceWaterfallState, y: f32, _rect: Rect) -> Option<u64> {
    if y < TRACE_RULER_H {
        return None;
    }
    let row = ((y - TRACE_RULER_H) / TRACE_ROW_H).floor() as usize;
    state.spans.get(row).map(|s| s.id)
}

/// Paints the distributed trace waterfall onto `ctx`.
pub fn paint_trace_waterfall(
    ctx: &mut DrawCtx<'_>,
    state: &TraceWaterfallState,
    _theme: &ThemeTokens,
) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.06, 0.07, 0.10, 1.0), 8.0);

    let total_ms = state.total_duration_ms();
    let timeline_w = (w - TRACE_LABEL_W - 14.0).max(60.0);
    let crit = if state.highlight_critical_path {
        state.critical_path_ids()
    } else {
        Vec::new()
    };

    // Ruler header.
    ctx.rounded_rect(0.0, 0.0, w, TRACE_RULER_H, 0.0, Color::rgba(0.11, 0.13, 0.18, 1.0));
    ctx.text(8.0, 5.0, TRACE_LABEL_W - 12.0, 16.0, format!("Trace {} ({total_ms:.1} ms)", state.trace_id), 11.0, Color::rgba(0.86, 0.90, 0.96, 1.0));
    for step in 0..=4 {
        let frac = step as f32 / 4.0;
        let x = TRACE_LABEL_W + frac * timeline_w;
        ctx.line(x, TRACE_RULER_H, x, h, 1.0, Color::rgba(0.20, 0.23, 0.30, 0.55));
        ctx.text(x + 3.0, 5.0, 64.0, 14.0, format!("{:.0}ms", total_ms * frac as f64), 10.0, Color::rgba(0.62, 0.66, 0.74, 1.0));
    }

    for (i, span) in state.spans.iter().enumerate() {
        let y = TRACE_RULER_H + i as f32 * TRACE_ROW_H;
        if y + TRACE_ROW_H > h {
            break;
        }
        if state.selected_span == Some(span.id) {
            ctx.rounded_rect(2.0, y + 1.0, w - 4.0, TRACE_ROW_H - 2.0, 4.0, Color::rgba(0.22, 0.34, 0.54, 0.45));
        }
        let indent = (state.span_depth(span.id) as f32 * 10.0).min(50.0);
        let label = format!("{}: {}", span.service, span.operation);
        ctx.text(8.0 + indent, y + 5.0, TRACE_LABEL_W - 14.0 - indent, 15.0, label, 10.5, Color::rgba(0.86, 0.89, 0.94, 1.0));

        let bx = TRACE_LABEL_W + (span.start_ms / total_ms) as f32 * timeline_w;
        let bw = ((span.duration_ms / total_ms) as f32 * timeline_w).max(6.0);
        let col = service_color(&span.service, span.status);
        ctx.rounded_rect(bx, y + 4.0, bw, TRACE_ROW_H - 8.0, 3.0, col);
        if crit.contains(&span.id) {
            ctx.line(bx, y + 4.0, bx + bw, y + 4.0, 2.0, Color::rgba(1.0, 0.88, 0.32, 0.95));
        }
        ctx.text(bx + bw + 4.0, y + 5.0, 60.0, 14.0, format!("{:.1}ms", span.duration_ms), 9.5, Color::rgba(0.72, 0.76, 0.84, 1.0));
    }
}

/// Renders the selected span metadata & OpenTelemetry tags panel.
#[must_use]
pub fn span_inspector_view(state: &TraceWaterfallState, theme: &ThemeTokens) -> impl View {
    let mut col = vstack(5.0).push(Text::new("Span Inspector").font_size(13.0));
    if let Some(s) = state.selected_span_ref() {
        col = col
            .push(Text::new(format!("{} — {}", s.service, s.operation)).font_size(12.5))
            .push(Text::new(format!(
                "Start: {:.1}ms  •  Duration: {:.1}ms  •  Status: {:?}",
                s.start_ms, s.duration_ms, s.status
            )).font_size(11.0));
        for (k, v) in &s.tags {
            col = col.push(
                container(Text::new(format!("{k} = {v}")).font_size(10.5))
                    .pad(4.0)
                    .rounded(4.0)
                    .background(theme.background),
            );
        }
    } else {
        col = col.push(Text::new("Click a span in the waterfall to inspect tags").font_size(11.5));
    }
    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
