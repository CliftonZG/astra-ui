//! Live Demo: API & Network Workbench
//! (HTTP/gRPC Request Builder, DNS/TCP/TLS/TTFB/Download Timing Waterfall, Hex/ASCII Packet Inspector).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_network_workbench`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_render::Rect;
use astra_style_layout::ThemeTokens;
use std::cell::RefCell;
use std::rc::Rc;

fn seed_request() -> ApiRequest {
    ApiRequest {
        method: HttpMethod::Post,
        url: "https://api.astra.dev/v1/deployments".into(),
        headers: vec![
            HeaderEntry { key: "Authorization".into(), value: "Bearer astra_live_***".into(), enabled: true },
            HeaderEntry { key: "Content-Type".into(), value: "application/json".into(), enabled: true },
            HeaderEntry { key: "X-Trace-Sample".into(), value: "1".into(), enabled: false },
        ],
        body: "{\n  \"region\": \"ap-southeast-1\",\n  \"replicas\": 3,\n  \"canary\": true\n}".into(),
    }
}

fn seed_response() -> ApiResponse {
    ApiResponse {
        status_code: 201,
        status_text: "Created".into(),
        size_bytes: 128,
        headers: vec![
            ("content-type".into(), "application/json".into()),
            ("x-request-id".into(), "req_01J9Z4A".into()),
        ],
        body: "{\n  \"id\": \"dep_8821\",\n  \"status\": \"rolling_out\",\n  \"region\": \"ap-southeast-1\"\n}".into(),
    }
}

fn seed_waterfall() -> NetworkWaterfallState {
    NetworkWaterfallState::new(vec![
        NetworkEntry {
            id: 1,
            method: HttpMethod::Post,
            path: "/v1/deployments".into(),
            status_code: 201,
            start_offset_ms: 0.0,
            timing: TimingBreakdown { dns_ms: 9.0, tcp_ms: 14.0, tls_ms: 21.0, ttfb_ms: 52.0, download_ms: 8.0 },
            payload: b"HTTP/2 201 Created\r\ncontent-type: application/json\r\n\r\n{\"id\":\"dep_8821\"}".to_vec(),
        },
        NetworkEntry {
            id: 2,
            method: HttpMethod::Get,
            path: "/v1/deployments/dep_8821".into(),
            status_code: 200,
            start_offset_ms: 60.0,
            timing: TimingBreakdown { dns_ms: 0.0, tcp_ms: 0.0, tls_ms: 0.0, ttfb_ms: 28.0, download_ms: 6.0 },
            payload: b"HTTP/2 200 OK\r\n\r\n{\"status\":\"healthy\",\"ready\":3}".to_vec(),
        },
        NetworkEntry {
            id: 3,
            method: HttpMethod::Grpc,
            path: "telemetry.Ingest/Push".into(),
            status_code: 200,
            start_offset_ms: 95.0,
            timing: TimingBreakdown { dns_ms: 4.0, tcp_ms: 8.0, tls_ms: 15.0, ttfb_ms: 18.0, download_ms: 12.0 },
            payload: vec![0x00, 0x00, 0x00, 0x00, 0x12, 0x0A, 0x08, b'a', b's', b't', b'r', b'a', b'-', b'u', b'i', 0x10, 0xC8, 0x01],
        },
    ])
}

fn main() {
    let tick = signal(0_u64);
    let url_input = signal("/v1/deployments".to_owned());
    let req = Rc::new(RefCell::new(seed_request()));
    let resp = Rc::new(RefCell::new(seed_response()));
    let waterfall = Rc::new(RefCell::new(seed_waterfall()));
    let hex = Rc::new(RefCell::new(HexInspectorState::new(
        "/v1/deployments",
        waterfall.borrow().entries[0].payload.clone(),
    )));

    let cfg = AppConfig::default()
        .title("Astra UI — API & Network Workbench")
        .size(1200.0, 740.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let bump = move || tick.update(|n| *n += 1);

        let wf_draw = Rc::clone(&waterfall);
        let wf_ptr = Rc::clone(&waterfall);
        let hex_ptr = Rc::clone(&hex);
        let wf_canvas = interactive_canvas_view(
            "net_timing_waterfall",
            1140.0,
            150.0,
            move |rect, dl| {
                let mut ctx = DrawCtx::new(rect, dl, None);
                paint_timing_waterfall(&mut ctx, &wf_draw.borrow(), &ThemeTokens::dark());
            },
            move |ev| {
                if let CanvasPointerEvent::Down { y, .. } = ev {
                    let mut wf = wf_ptr.borrow_mut();
                    if let Some(id) = hit_test_network_row(&wf, y, Rect::new(0.0, 0.0, 1140.0, 150.0)) {
                        wf.selected_entry = Some(id);
                        if let Some(e) = wf.selected_entry_ref() {
                            *hex_ptr.borrow_mut() = HexInspectorState::new(e.path.clone(), e.payload.clone());
                        }
                        bump();
                    }
                }
            },
        );

        let toolbar = HStack::new(8.0)
            .push(text_field_bind("Request path...", url_input).width(260.0))
            .push(button("Send Request").style(ButtonStyle::Primary).on_click({
                let req = Rc::clone(&req);
                let wf = Rc::clone(&waterfall);
                let hex = Rc::clone(&hex);
                move || {
                    let r = req.borrow();
                    let mut w = wf.borrow_mut();
                    let id = w.entries.iter().map(|e| e.id).max().unwrap_or(0) + 1;
                    let payload = format!("HTTP/2 200 OK\r\n\r\n{{\"request_id\":{id},\"method\":\"{}\"}}", r.method.label()).into_bytes();
                    w.entries.push(NetworkEntry {
                        id,
                        method: r.method,
                        path: format!("/v1/req/{id}"),
                        status_code: 200,
                        start_offset_ms: (id as f64 - 1.0) * 20.0,
                        timing: TimingBreakdown { dns_ms: 3.0, tcp_ms: 6.0, tls_ms: 11.0, ttfb_ms: 34.0, download_ms: 7.0 },
                        payload: payload.clone(),
                    });
                    w.selected_entry = Some(id);
                    *hex.borrow_mut() = HexInspectorState::new(format!("/v1/req/{id}"), payload);
                    bump();
                }
            }))
            .push(button("Cycle Verb").style(ButtonStyle::Secondary).on_click({
                let req = Rc::clone(&req);
                move || {
                    let mut r = req.borrow_mut();
                    r.method = match r.method {
                        HttpMethod::Get => HttpMethod::Post,
                        HttpMethod::Post => HttpMethod::Put,
                        HttpMethod::Put => HttpMethod::Delete,
                        HttpMethod::Delete => HttpMethod::Grpc,
                        HttpMethod::Patch | HttpMethod::Grpc => HttpMethod::Get,
                    };
                    bump();
                }
            }))
            .push(button("Next Hex Byte").style(ButtonStyle::Secondary).on_click({
                let hex = Rc::clone(&hex);
                move || {
                    let mut h = hex.borrow_mut();
                    if !h.bytes.is_empty() {
                        let next = (h.selected_offset.unwrap_or(0) + 1) % h.bytes.len();
                        h.selected_offset = Some(next);
                    }
                    bump();
                }
            }));

        let top_panes = HStack::new(12.0)
            .push(request_builder_view(&req.borrow(), &theme))
            .push(response_viewer_view(&resp.borrow(), &theme));

        container(
            VStack::new(10.0)
                .push(Text::new("API & Network Workbench — Request Builder, Timing Waterfall & Hex Inspector").font_size(17.0))
                .push(toolbar)
                .push(top_panes)
                .push(wf_canvas)
                .push(hex_inspector_view(&hex.borrow(), &theme)),
        )
        .pad(14.0)
        .background(theme.background)
    });
}
