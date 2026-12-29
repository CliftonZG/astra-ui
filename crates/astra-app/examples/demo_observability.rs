//! Live Demo: Observability, APM & Profiler Studio
//! (Distributed Trace Waterfall + Span Inspector, Interactive CPU Flamegraph, Structured Logs).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_observability`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_render::Rect;
use astra_style_layout::ThemeTokens;
use std::cell::RefCell;
use std::rc::Rc;

fn seed_trace() -> TraceWaterfallState {
    TraceWaterfallState::new(
        "tr-9f2a8c",
        vec![
            TraceSpan {
                id: 1,
                parent_id: None,
                service: "api-gateway".into(),
                operation: "POST /v1/checkout".into(),
                start_ms: 0.0,
                duration_ms: 148.0,
                status: SpanStatus::Ok,
                tags: vec![
                    ("http.method".into(), "POST".into()),
                    ("http.status_code".into(), "200".into()),
                    ("region".into(), "ap-southeast-1".into()),
                ],
            },
            TraceSpan {
                id: 2,
                parent_id: Some(1),
                service: "auth-svc".into(),
                operation: "verify_session_jwt".into(),
                start_ms: 4.0,
                duration_ms: 14.5,
                status: SpanStatus::Ok,
                tags: vec![("cache.hit".into(), "true".into())],
            },
            TraceSpan {
                id: 3,
                parent_id: Some(1),
                service: "inventory-svc".into(),
                operation: "reserve_sku_batch".into(),
                start_ms: 20.0,
                duration_ms: 36.0,
                status: SpanStatus::Ok,
                tags: vec![("sku.count".into(), "3".into())],
            },
            TraceSpan {
                id: 4,
                parent_id: Some(1),
                service: "payments-svc".into(),
                operation: "authorize_card".into(),
                start_ms: 22.0,
                duration_ms: 118.0,
                status: SpanStatus::Slow,
                tags: vec![("provider".into(), "stripe-ap".into()), ("retry.count".into(), "1".into())],
            },
            TraceSpan {
                id: 5,
                parent_id: Some(4),
                service: "payments-db".into(),
                operation: "INSERT ledger_entries".into(),
                start_ms: 48.0,
                duration_ms: 88.0,
                status: SpanStatus::Error,
                tags: vec![
                    ("db.system".into(), "postgresql".into()),
                    ("error.kind".into(), "serialization_retry".into()),
                ],
            },
        ],
    )
}

fn seed_flamegraph() -> FlamegraphState {
    FlamegraphState::new(
        "CPU Flamegraph — Frame #4821 (16.4 ms)",
        vec![
            FlameFrame { id: 1, label: "astra::render_frame".into(), module: "astra".into(), depth: 0, start_pct: 0.0, width_pct: 1.0, self_ms: 0.8, total_ms: 16.4 },
            FlameFrame { id: 2, label: "reactive::flush_memos".into(), module: "reactive".into(), depth: 1, start_pct: 0.0, width_pct: 0.16, self_ms: 1.1, total_ms: 2.6 },
            FlameFrame { id: 3, label: "layout::compute_flex".into(), module: "layout".into(), depth: 1, start_pct: 0.16, width_pct: 0.34, self_ms: 1.5, total_ms: 5.6 },
            FlameFrame { id: 4, label: "text::shape_rustybuzz".into(), module: "text".into(), depth: 2, start_pct: 0.18, width_pct: 0.22, self_ms: 3.1, total_ms: 3.6 },
            FlameFrame { id: 5, label: "wgpu::encode_passes".into(), module: "render".into(), depth: 1, start_pct: 0.50, width_pct: 0.50, self_ms: 2.4, total_ms: 8.2 },
            FlameFrame { id: 6, label: "kawase_blur_pass".into(), module: "shader".into(), depth: 2, start_pct: 0.52, width_pct: 0.26, self_ms: 4.3, total_ms: 4.3 },
            FlameFrame { id: 7, label: "glyph_atlas_upload".into(), module: "render".into(), depth: 2, start_pct: 0.78, width_pct: 0.18, self_ms: 2.9, total_ms: 2.9 },
        ],
    )
}

fn seed_logs() -> LogExplorerState {
    LogExplorerState::new(vec![
        LogRecord { id: 1, timestamp: "13:44:01.012".into(), level: LogLevel::Debug, service: "api-gateway".into(), message: "Accepted TLS 1.3 connection from 10.24.0.8".into(), trace_id: Some("tr-9f2a8c".into()) },
        LogRecord { id: 2, timestamp: "13:44:01.028".into(), level: LogLevel::Info, service: "auth-svc".into(), message: "JWT verified via edge JWKS cache".into(), trace_id: Some("tr-9f2a8c".into()) },
        LogRecord { id: 3, timestamp: "13:44:01.064".into(), level: LogLevel::Warn, service: "payments-svc".into(), message: "Upstream p99 latency > 100ms, enabling hedged retry".into(), trace_id: Some("tr-9f2a8c".into()) },
        LogRecord { id: 4, timestamp: "13:44:01.118".into(), level: LogLevel::Error, service: "payments-db".into(), message: "SQLSTATE 40001 serialization conflict on ledger_entries (retried)".into(), trace_id: Some("tr-9f2a8c".into()) },
        LogRecord { id: 5, timestamp: "13:44:01.150".into(), level: LogLevel::Info, service: "api-gateway".into(), message: "POST /v1/checkout completed in 148.0ms".into(), trace_id: Some("tr-9f2a8c".into()) },
    ])
}

fn main() {
    let tick = signal(0_u64);
    let show_critical = signal(true);
    let log_filter = signal(String::new());
    let trace = Rc::new(RefCell::new(seed_trace()));
    let flame = Rc::new(RefCell::new(seed_flamegraph()));
    let logs = Rc::new(RefCell::new(seed_logs()));

    let cfg = AppConfig::default()
        .title("Astra UI — Observability, APM & Profiler Studio")
        .size(1200.0, 740.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let bump = move || tick.update(|n| *n += 1);

        trace.borrow_mut().highlight_critical_path = show_critical.get();
        let tr_draw = Rc::clone(&trace);
        logs.borrow_mut().search_query = log_filter.get();
        let tr_ptr = Rc::clone(&trace);
        let trace_canvas = interactive_canvas_view(
            "obs_trace_waterfall",
            820.0,
            180.0,
            move |rect, dl| {
                let mut ctx = DrawCtx::new(rect, dl, None);
                paint_trace_waterfall(&mut ctx, &tr_draw.borrow(), &ThemeTokens::dark());
            },
            move |ev| {
                if let CanvasPointerEvent::Down { y, .. } = ev {
                    let mut t = tr_ptr.borrow_mut();
                    if let Some(id) = hit_test_trace_row(&t, y, Rect::new(0.0, 0.0, 820.0, 180.0)) {
                        t.selected_span = Some(id);
                        bump();
                    }
                }
            },
        );

        let fg_draw = Rc::clone(&flame);
        let fg_ptr = Rc::clone(&flame);
        let flame_canvas = interactive_canvas_view(
            "obs_cpu_flamegraph",
            820.0,
            150.0,
            move |rect, dl| {
                let mut ctx = DrawCtx::new(rect, dl, None);
                paint_flamegraph(&mut ctx, &fg_draw.borrow(), &ThemeTokens::dark());
            },
            move |ev| {
                if let CanvasPointerEvent::Down { x, y, .. } = ev {
                    let mut f = fg_ptr.borrow_mut();
                    if let Some(id) = hit_test_flamegraph(&f, x, y, Rect::new(0.0, 0.0, 820.0, 150.0)) {
                        f.selected_frame = Some(id);
                        f.zoom_root = Some(id);
                        bump();
                    }
                }
            },
        );

        let toolbar = HStack::new(8.0)
            .push(button("Toggle Critical Path").style(ButtonStyle::Primary).on_click({
                let trace = Rc::clone(&trace);
                move || {
                    let mut t = trace.borrow_mut();
                    t.highlight_critical_path = !t.highlight_critical_path;
                    bump();
                }
            }))
            .push(button("Reset Flame Zoom").style(ButtonStyle::Secondary).on_click({
                let flame = Rc::clone(&flame);
                move || {
                    flame.borrow_mut().reset_zoom();
                    bump();
                }
            }))
            .push(button("Highlight 'render'").style(ButtonStyle::Secondary).on_click({
                let flame = Rc::clone(&flame);
                move || {
                    let mut f = flame.borrow_mut();
                    f.search_query = if f.search_query.is_empty() { "render".into() } else { String::new() };
                    bump();
                }
            }))
            .push(button("Logs: All").style(ButtonStyle::Secondary).on_click({
                let logs = Rc::clone(&logs);
                move || {
                    logs.borrow_mut().min_level = LogLevel::Debug;
                    bump();
                }
            }))
            .push(button("Logs: Warn+").style(ButtonStyle::Secondary).on_click({
                let logs = Rc::clone(&logs);
                move || {
                    logs.borrow_mut().min_level = LogLevel::Warn;
                    bump();
                }
            }));

        let top_row = HStack::new(12.0)
            .push(VStack::new(10.0).push(trace_canvas).push(flame_canvas))
            .push(span_inspector_view(&trace.borrow(), &theme));

        container(
            VStack::new(10.0)
                .push(Text::new("Observability, APM & Profiler Studio").font_size(17.0))
                .push(toolbar)
                .push(
                    HStack::new(12.0)
                        .push(checkbox_bind("Critical Path", show_critical))
                        .push(text_field_bind("Filter logs...", log_filter).width(240.0)),
                )
                .push(top_row)
                .push(log_explorer_view(&logs.borrow(), &theme)),
        )
        .pad(14.0)
        .background(theme.background)
    });
}
