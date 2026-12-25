//! Inline rich-text span model inspired by Slint's `styled_text.rs`.
//!
//! Allows bold, italic, underline, strikethrough, color overrides, and hyperlinks inside a
//! single paragraph string without creating separate widget nodes.

use std::ops::Range;

/// Visual styling overrides applied to a UTF-8 byte range inside [`StyledText`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpanStyle {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub underline: bool,
    pub wavy_underline: bool,
    pub strikethrough: bool,
    pub color_rgba: Option<[f32; 4]>,
    pub bg_rgba: Option<[f32; 4]>,
    pub link: Option<String>,
}

/// Styled slice pointing into a [`StyledText`] backing buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct StyledSpan {
    pub range: Range<usize>,
    pub style: SpanStyle,
}

/// Backing text buffer paired with ordered non-overlapping inline style spans.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StyledText {
    text: String,
    spans: Vec<StyledSpan>,
}

impl StyledText {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends plain text with default styling.
    #[must_use]
    pub fn push(mut self, segment: &str) -> Self {
        self.text.push_str(segment);
        self
    }

    /// Appends `segment` with explicit [`SpanStyle`] overrides.
    #[must_use]
    pub fn push_styled(mut self, segment: &str, style: SpanStyle) -> Self {
        let start = self.text.len();
        self.text.push_str(segment);
        let end = self.text.len();
        if end > start {
            self.spans.push(StyledSpan {
                range: start..end,
                style,
            });
        }
        self
    }

    /// Appends bold text.
    #[must_use]
    pub fn bold(self, segment: &str) -> Self {
        self.push_styled(
            segment,
            SpanStyle {
                bold: true,
                ..SpanStyle::default()
            },
        )
    }

    /// Appends inline monospace code text.
    #[must_use]
    pub fn code(self, segment: &str) -> Self {
        self.push_styled(
            segment,
            SpanStyle {
                code: true,
                ..SpanStyle::default()
            },
        )
    }

    /// Appends clickable underlined link text.
    #[must_use]
    pub fn link(self, segment: &str, url: impl Into<String>) -> Self {
        self.push_styled(
            segment,
            SpanStyle {
                underline: true,
                link: Some(url.into()),
                ..SpanStyle::default()
            },
        )
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn spans(&self) -> &[StyledSpan] {
        &self.spans
    }

    /// Finds the active [`SpanStyle`] at UTF-8 byte offset `byte_idx`.
    #[must_use]
    pub fn style_at(&self, byte_idx: usize) -> Option<&SpanStyle> {
        self.spans
            .iter()
            .find(|s| byte_idx >= s.range.start && byte_idx < s.range.end)
            .map(|s| &s.style)
    }

    /// Returns the link URL covering `byte_idx`, if any.
    #[must_use]
    pub fn link_at(&self, byte_idx: usize) -> Option<&str> {
        self.style_at(byte_idx)?.link.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styled_text_tracks_utf8_spans_and_links() {
        let st = StyledText::new()
            .push("Read ")
            .bold("Astra")
            .push(" ")
            .link("docs", "https://example.com/docs");
        assert_eq!(st.text(), "Read Astra docs");
        assert!(st.style_at(0).is_none());
        assert!(st.style_at(6).is_some_and(|s| s.bold));
        assert_eq!(st.link_at(12), Some("https://example.com/docs"));
        assert!(st.style_at(12).is_some_and(|s| s.underline));
    }
}
