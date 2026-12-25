//! Multi-span inline rich text primitives (`SharedText`, `RichSpan`, `TextDecoration`)
//! and overlap-merging span segmentation shared across GPU and software renderers.

use crate::display_list::{ColorRgba, TextWeightStyle};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

/// Cheaply cloneable immutable text backing for [`crate::DrawCommand::RichTextRun`].
///
/// Static literals allocate zero bytes; owned buffers share an `Arc<str>` in O(1) time.
#[derive(Clone)]
pub enum SharedText {
    Static(&'static str),
    Owned(Arc<str>),
}

impl SharedText {
    /// Wraps a static string literal with zero heap allocation.
    #[must_use]
    pub const fn new_static(s: &'static str) -> Self {
        Self::Static(s)
    }

    /// Borrows the underlying UTF-8 slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Static(s) => s,
            Self::Owned(s) => s.as_ref(),
        }
    }
}

impl Default for SharedText {
    fn default() -> Self {
        Self::Static("")
    }
}

impl Deref for SharedText {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for SharedText {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl PartialEq for SharedText {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for SharedText {}

impl fmt::Debug for SharedText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl fmt::Display for SharedText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&'static str> for SharedText {
    fn from(s: &'static str) -> Self {
        Self::Static(s)
    }
}

impl From<String> for SharedText {
    fn from(s: String) -> Self {
        if s.is_empty() {
            Self::Static("")
        } else {
            Self::Owned(Arc::from(s))
        }
    }
}

impl From<Arc<str>> for SharedText {
    fn from(s: Arc<str>) -> Self {
        Self::Owned(s)
    }
}

impl Serialize for SharedText {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for SharedText {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::from)
    }
}

/// Inline text decoration rendered under or across a [`RichSpan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TextDecoration {
    #[default]
    None,
    /// Crisp solid underline (links, IME preedit, emphasis).
    Underline,
    /// Diagnostic wavy/squiggle underline (errors, warnings, info).
    WavyUnderline,
    /// Horizontal strikethrough line.
    Strikethrough,
}

/// Style, highlight, and decoration overrides for a byte range inside a [`crate::DrawCommand::RichTextRun`].
///
/// Spans may overlap (e.g. a syntax-colored token overlapped by a search highlight and a
/// diagnostic wavy underline): later spans override only the fields they explicitly set.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RichSpan {
    /// Inclusive UTF-8 byte start inside `RichTextRun::text`.
    pub start: usize,
    /// Exclusive UTF-8 byte end inside `RichTextRun::text`.
    pub end: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorRgba>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<TextWeightStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<ColorRgba>,
    /// Corner radius for `background` (`0.0` for flat highlight, `> 0.0` for inline code pills).
    #[serde(default)]
    pub background_radius: f32,
    #[serde(default)]
    pub decoration: TextDecoration,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decoration_color: Option<ColorRgba>,
}

impl RichSpan {
    /// Creates an empty style span covering `[start, end)`.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self {
            start,
            end,
            color: None,
            style: None,
            background: None,
            background_radius: 0.0,
            decoration: TextDecoration::None,
            decoration_color: None,
        }
    }

    #[must_use]
    pub const fn color(mut self, color: ColorRgba) -> Self {
        self.color = Some(color);
        self
    }

    #[must_use]
    pub const fn style(mut self, style: TextWeightStyle) -> Self {
        self.style = Some(style);
        self
    }

    #[must_use]
    pub const fn background(mut self, color: ColorRgba) -> Self {
        self.background = Some(color);
        self
    }

    #[must_use]
    pub const fn code_pill(mut self, bg: ColorRgba, radius: f32) -> Self {
        self.style = Some(TextWeightStyle::Mono);
        self.background = Some(bg);
        self.background_radius = radius;
        self
    }

    #[must_use]
    pub const fn underline(mut self, color: Option<ColorRgba>) -> Self {
        self.decoration = TextDecoration::Underline;
        self.decoration_color = color;
        self
    }

    #[must_use]
    pub const fn wavy_underline(mut self, color: ColorRgba) -> Self {
        self.decoration = TextDecoration::WavyUnderline;
        self.decoration_color = Some(color);
        self
    }

    #[must_use]
    pub const fn strikethrough(mut self, color: Option<ColorRgba>) -> Self {
        self.decoration = TextDecoration::Strikethrough;
        self.decoration_color = color;
        self
    }

    /// Returns a copy with all RGBA alphas scaled by `factor`.
    #[must_use]
    pub fn scale_opacity(&self, factor: f32) -> Self {
        Self {
            color: self.color.map(|c| c.scale_alpha(factor)),
            background: self.background.map(|c| c.scale_alpha(factor)),
            decoration_color: self.decoration_color.map(|c| c.scale_alpha(factor)),
            ..*self
        }
    }
}

/// Contiguous, non-overlapping segment produced by [`resolve_rich_segments`].
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedRichSegment<'a> {
    pub slice: &'a str,
    pub style: TextWeightStyle,
    pub color: ColorRgba,
    pub background: Option<ColorRgba>,
    pub background_radius: f32,
    pub decoration: TextDecoration,
    pub decoration_color: ColorRgba,
}

fn snap_floor_boundary(text: &str, idx: usize) -> usize {
    let mut i = idx.min(text.len());
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn snap_ceil_boundary(text: &str, idx: usize) -> usize {
    let mut i = idx.min(text.len());
    while i < text.len() && !text.is_char_boundary(i) {
        i += 1;
    }
    i
}

/// Splits `text` into contiguous non-overlapping segments, merging overlapping [`RichSpan`]s
/// cleanly in declaration order without panicking on out-of-bounds or mid-UTF-8 indices.
#[must_use]
pub fn resolve_rich_segments<'a>(
    text: &'a str,
    default_style: TextWeightStyle,
    default_color: ColorRgba,
    spans: &[RichSpan],
) -> Vec<ResolvedRichSegment<'a>> {
    if text.is_empty() {
        return Vec::new();
    }
    if spans.is_empty() {
        return vec![ResolvedRichSegment {
            slice: text,
            style: default_style,
            color: default_color,
            background: None,
            background_radius: 0.0,
            decoration: TextDecoration::None,
            decoration_color: default_color,
        }];
    }

    let clamped: Vec<(usize, usize, &RichSpan)> = spans
        .iter()
        .filter_map(|s| {
            let a = snap_floor_boundary(text, s.start);
            let b = snap_ceil_boundary(text, s.end);
            (a < b).then_some((a, b, s))
        })
        .collect();

    let mut cuts = Vec::with_capacity(clamped.len() * 2 + 2);
    cuts.push(0);
    cuts.push(text.len());
    for &(a, b, _) in &clamped {
        cuts.push(a);
        cuts.push(b);
    }
    cuts.sort_unstable();
    cuts.dedup();

    let mut out = Vec::with_capacity(cuts.len().saturating_sub(1));
    for win in cuts.windows(2) {
        let (a, b) = (win[0], win[1]);
        if a >= b {
            continue;
        }
        let mut style = default_style;
        let mut color = default_color;
        let mut background = None;
        let mut background_radius = 0.0;
        let mut decoration = TextDecoration::None;
        let mut decoration_color = None;

        for &(sa, sb, span) in &clamped {
            if sa <= a && sb >= b {
                if let Some(st) = span.style {
                    style = st;
                }
                if let Some(c) = span.color {
                    color = c;
                }
                if let Some(bg) = span.background {
                    background = Some(bg);
                    background_radius = span.background_radius;
                }
                if span.decoration != TextDecoration::None {
                    decoration = span.decoration;
                    decoration_color = span.decoration_color;
                }
            }
        }

        out.push(ResolvedRichSegment {
            slice: &text[a..b],
            style,
            color,
            background,
            background_radius,
            decoration,
            decoration_color: decoration_color.unwrap_or(color),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: ColorRgba = ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    const BLUE: ColorRgba = ColorRgba { r: 0.2, g: 0.6, b: 1.0, a: 1.0 };
    const RED: ColorRgba = ColorRgba { r: 1.0, g: 0.2, b: 0.2, a: 1.0 };
    const YELLOW: ColorRgba = ColorRgba { r: 1.0, g: 0.9, b: 0.2, a: 0.35 };

    #[test]
    fn overlapping_syntax_highlight_and_squiggle_merge_without_panic() {
        let text = "let x = foo();";
        let spans = vec![
            RichSpan::new(0, 3).color(BLUE).style(TextWeightStyle::MonoBold),
            RichSpan::new(8, 11).background(YELLOW),
            RichSpan::new(6, 13).wavy_underline(RED),
        ];
        let segs = resolve_rich_segments(text, TextWeightStyle::Mono, WHITE, &spans);
        assert_eq!(segs[0].slice, "let");
        assert_eq!(segs[0].color, BLUE);
        assert_eq!(segs[0].style, TextWeightStyle::MonoBold);
        let foo = segs.iter().find(|s| s.slice == "foo").expect("foo segment");
        assert_eq!(foo.background, Some(YELLOW));
        assert_eq!(foo.decoration, TextDecoration::WavyUnderline);
        assert_eq!(foo.decoration_color, RED);
    }

    #[test]
    fn out_of_bounds_and_mid_utf8_spans_clamp_safely() {
        let text = "a世界b";
        let spans = vec![RichSpan::new(2, 999).color(RED)];
        let segs = resolve_rich_segments(text, TextWeightStyle::Sans, WHITE, &spans);
        assert_eq!(segs.iter().map(|s| s.slice).collect::<String>(), text);
    }
}
