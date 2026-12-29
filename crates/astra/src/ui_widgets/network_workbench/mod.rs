//! API & Network Workbench Suite (HTTP/gRPC Request Builder, Timing Waterfall, Hex/ASCII Inspector).

pub mod hex_inspector;
pub mod request;
pub mod timing;

pub use hex_inspector::{format_hex_row, hex_inspector_view, HexInspectorState};
pub use request::{
    request_builder_view, response_viewer_view, ApiRequest, ApiResponse, HeaderEntry, HttpMethod,
};
pub use timing::{
    hit_test_network_row, paint_timing_waterfall, NetworkEntry, NetworkWaterfallState,
    TimingBreakdown, NET_HEADER_H, NET_LABEL_W, NET_ROW_H,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::draw_ctx::DrawCtx;
    use astra_render::{DisplayList, Rect};
    use astra_style_layout::ThemeTokens;

    #[test]
    fn timing_breakdown_and_waterfall_paint_work() {
        let timing = TimingBreakdown { dns_ms: 8.0, tcp_ms: 14.0, tls_ms: 22.0, ttfb_ms: 48.0, download_ms: 12.0 };
        assert!((timing.total_ms() - 104.0).abs() < 1e-6);

        let wf = NetworkWaterfallState::new(vec![NetworkEntry {
            id: 1,
            method: HttpMethod::Post,
            path: "/v1/orders".into(),
            status_code: 201,
            start_offset_ms: 0.0,
            timing,
            payload: b"{\"ok\":true}".to_vec(),
        }]);
        let rect = Rect::new(0.0, 0.0, 680.0, 180.0);
        assert_eq!(hit_test_network_row(&wf, NET_HEADER_H + 5.0, rect), Some(1));

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(rect, &mut dl, None);
            paint_timing_waterfall(&mut ctx, &wf, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
    }

    #[test]
    fn hex_inspector_formatting_works() {
        let (off, hex, ascii) = format_hex_row(0, b"HTTP/2\x00\xFF", 8);
        assert_eq!(off, "0000");
        assert!(hex.starts_with("48 54 54 50 2F 32 00 FF"));
        assert_eq!(ascii, "HTTP/2..");
    }

    #[test]
    fn request_response_views_build_cleanly() {
        let req = ApiRequest {
            method: HttpMethod::Get,
            url: "https://api.astra.dev/v1/health".into(),
            headers: vec![HeaderEntry { key: "Accept".into(), value: "application/json".into(), enabled: true }],
            body: String::new(),
        };
        let resp = ApiResponse {
            status_code: 200,
            status_text: "OK".into(),
            size_bytes: 18,
            headers: vec![("content-type".into(), "application/json".into())],
            body: "{\"status\":\"ok\"}".into(),
        };
        let theme = ThemeTokens::dark();
        let _ = request_builder_view(&req, &theme);
        let _ = response_viewer_view(&resp, &theme);
    }
}
