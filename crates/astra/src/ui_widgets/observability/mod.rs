//! Observability, APM & Profiler Suite (Distributed Trace Waterfall, CPU Flamegraph, Structured Logs).

pub mod flamegraph;
pub mod logs;
pub mod trace;

pub use flamegraph::{
    hit_test_flamegraph, paint_flamegraph, FlameFrame, FlamegraphState, FLAME_HEADER_H, FLAME_ROW_H,
};
pub use logs::{log_explorer_view, LogExplorerState, LogLevel, LogRecord};
pub use trace::{
    hit_test_trace_row, paint_trace_waterfall, span_inspector_view, SpanStatus, TraceSpan,
    TraceWaterfallState, TRACE_LABEL_W, TRACE_ROW_H, TRACE_RULER_H,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::draw_ctx::DrawCtx;
    use astra_render::{DisplayList, Rect};
    use astra_style_layout::ThemeTokens;

    #[test]
    fn trace_waterfall_critical_path_and_paint_work() {
        let trace = TraceWaterfallState::new(
            "tr-9f2a",
            vec![
                TraceSpan {
                    id: 1,
                    parent_id: None,
                    service: "api-gateway".into(),
                    operation: "POST /checkout".into(),
                    start_ms: 0.0,
                    duration_ms: 120.0,
                    status: SpanStatus::Ok,
                    tags: vec![("http.status".into(), "200".into())],
                },
                TraceSpan {
                    id: 2,
                    parent_id: Some(1),
                    service: "auth-svc".into(),
                    operation: "verify_jwt".into(),
                    start_ms: 4.0,
                    duration_ms: 18.0,
                    status: SpanStatus::Ok,
                    tags: vec![],
                },
                TraceSpan {
                    id: 3,
                    parent_id: Some(1),
                    service: "payments-db".into(),
                    operation: "INSERT ledger".into(),
                    start_ms: 24.0,
                    duration_ms: 92.0,
                    status: SpanStatus::Slow,
                    tags: vec![],
                },
            ],
        );
        assert_eq!(trace.critical_path_ids(), vec![1, 3]);
        assert_eq!(trace.span_depth(3), 1);

        let rect = Rect::new(0.0, 0.0, 720.0, 220.0);
        assert_eq!(hit_test_trace_row(&trace, TRACE_RULER_H + 5.0, rect), Some(1));

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(rect, &mut dl, None);
            paint_trace_waterfall(&mut ctx, &trace, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
    }

    #[test]
    fn flamegraph_zoom_hit_test_and_paint_work() {
        let mut fg = FlamegraphState::new(
            "CPU Profile (16.4ms frame)",
            vec![
                FlameFrame { id: 1, label: "render_frame".into(), module: "astra".into(), depth: 0, start_pct: 0.0, width_pct: 1.0, self_ms: 1.2, total_ms: 16.4 },
                FlameFrame { id: 2, label: "layout_pass".into(), module: "layout".into(), depth: 1, start_pct: 0.0, width_pct: 0.45, self_ms: 2.0, total_ms: 7.4 },
                FlameFrame { id: 3, label: "wgpu_submit".into(), module: "render".into(), depth: 1, start_pct: 0.45, width_pct: 0.55, self_ms: 4.5, total_ms: 9.0 },
            ],
        );
        let rect = Rect::new(0.0, 0.0, 640.0, 180.0);
        assert_eq!(hit_test_flamegraph(&fg, 80.0, FLAME_HEADER_H + FLAME_ROW_H + 5.0, rect), Some(2));
        fg.zoom_root = Some(2);
        let vis = fg.visible_frames();
        assert_eq!(vis.len(), 1);
        assert!((vis[0].2 - 1.0).abs() < 1e-4);

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(rect, &mut dl, None);
            paint_flamegraph(&mut ctx, &fg, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
    }

    #[test]
    fn log_explorer_filtering_and_counts_work() {
        let mut logs = LogExplorerState::new(vec![
            LogRecord { id: 1, timestamp: "13:44:01".into(), level: LogLevel::Info, service: "gateway".into(), message: "Request accepted".into(), trace_id: Some("tr-9f2a".into()) },
            LogRecord { id: 2, timestamp: "13:44:02".into(), level: LogLevel::Error, service: "payments-db".into(), message: "Deadlock retry".into(), trace_id: Some("tr-9f2a".into()) },
        ]);
        assert_eq!(logs.level_counts(), [0, 1, 0, 1]);
        logs.min_level = LogLevel::Warn;
        assert_eq!(logs.filtered_records().len(), 1);
    }
}
