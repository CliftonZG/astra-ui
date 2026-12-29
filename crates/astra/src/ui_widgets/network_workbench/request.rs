//! HTTP / gRPC Request Builder & Response Viewer (Postman / Insomnia).

use crate::ui::{container, hstack, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// HTTP / RPC request verb.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Grpc,
}

impl HttpMethod {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
            Self::Grpc => "gRPC",
        }
    }

    #[must_use]
    pub const fn badge_color(self) -> Color {
        match self {
            Self::Get => Color::rgba(0.16, 0.56, 0.36, 0.85),
            Self::Post => Color::rgba(0.76, 0.52, 0.14, 0.85),
            Self::Put | Self::Patch => Color::rgba(0.24, 0.48, 0.82, 0.85),
            Self::Delete => Color::rgba(0.76, 0.22, 0.26, 0.85),
            Self::Grpc => Color::rgba(0.56, 0.30, 0.82, 0.85),
        }
    }
}

/// One HTTP header key-value pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderEntry {
    pub key: String,
    pub value: String,
    pub enabled: bool,
}

/// Outbound API request definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<HeaderEntry>,
    pub body: String,
}

/// Received API response payload and metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiResponse {
    pub status_code: u16,
    pub status_text: String,
    pub size_bytes: usize,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// Renders the HTTP/gRPC request builder card.
#[must_use]
pub fn request_builder_view(req: &ApiRequest, theme: &ThemeTokens) -> impl View {
    let mut col = vstack(6.0)
        .push(Text::new("Request Builder").font_size(13.0))
        .push(
            hstack(8.0)
                .push(container(Text::new(req.method.label()).font_size(11.5)).pad(5.0).rounded(4.0).background(req.method.badge_color()))
                .push(container(Text::new(&req.url).font_size(11.5)).pad(5.0).rounded(4.0).background(theme.background)),
        )
        .push(Text::new(format!("Headers ({} enabled)", req.headers.iter().filter(|h| h.enabled).count())).font_size(11.0));

    for h in &req.headers {
        let prefix = if h.enabled { "☑" } else { "☐" };
        col = col.push(
            container(Text::new(format!("{prefix} {}: {}", h.key, h.value)).font_size(10.5))
                .pad(4.0)
                .rounded(4.0)
                .background(theme.background),
        );
    }

    if !req.body.is_empty() {
        col = col.push(
            container(Text::new(&req.body).font_size(10.5))
                .pad(6.0)
                .rounded(5.0)
                .background(theme.background),
        );
    }

    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}

/// Renders the API response status, headers, and formatted body.
#[must_use]
pub fn response_viewer_view(resp: &ApiResponse, theme: &ThemeTokens) -> impl View {
    let status_bg = if resp.status_code < 300 {
        Color::rgba(0.14, 0.44, 0.28, 0.85)
    } else if resp.status_code < 400 {
        Color::rgba(0.56, 0.42, 0.14, 0.85)
    } else {
        Color::rgba(0.56, 0.16, 0.20, 0.85)
    };
    let col = vstack(6.0)
        .push(
            hstack(8.0)
                .push(Text::new("Response").font_size(13.0))
                .push(
                    container(Text::new(format!("{} {}", resp.status_code, resp.status_text)).font_size(11.0))
                        .pad(4.0)
                        .rounded(4.0)
                        .background(status_bg),
                )
                .push(Text::new(format!("{} B", resp.size_bytes)).font_size(11.0)),
        )
        .push(
            container(Text::new(&resp.body).font_size(10.5))
                .pad(8.0)
                .rounded(5.0)
                .background(theme.background),
        );
    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
