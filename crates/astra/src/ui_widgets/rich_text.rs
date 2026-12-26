//! Declarative multi-span [`RichText`] widget (`rich_text(...)`) lowered to
//! [`astra_render::DrawCommand::RichTextRun`].
//!
//! # Example
//!
//! ```rust
//! use astra::prelude::*;
//! use astra_render::{ColorRgba, RichSpan, TextWeightStyle};
//!
//! let err = ColorRgba { r: 0.95, g: 0.25, b: 0.25, a: 1.0 };
//! let view = rich_text("let value = broken();")
//!     .font_size(13.0)
//!     .default_style(TextWeightStyle::Mono)
//!     .span(RichSpan::new(12, 18).wavy_underline(err));
//! # let _ = view;
//! ```

use astra_render::{
    resolve_rich_segments, ColorRgba, DisplayList, DrawCommand, Rect, RichSpan, SharedText,
    TextDecoration, TextWeightStyle,
};
use astra_style_layout::{Color, ThemeTokens};
use astra_text::{FontStyle, StyledText, TextEngine};
use astra_widgets::{SharedString, View, ViewId, ViewModifier, ViewNode};
use std::sync::Arc;

/// Zero-copy conversion from [`SharedString`] (`astra-widgets`) to [`SharedText`] (`astra-render`).
#[must_use]
pub fn shared_text(s: &SharedString) -> SharedText {
    match s {
        SharedString::Static(lit) => SharedText::Static(lit),
        SharedString::Owned(arc) => SharedText::Owned(Arc::clone(arc)),
    }
}

/// Declarative multi-span inline rich text view.
#[derive(Debug, Clone, PartialEq)]
pub struct RichText {
    pub text: SharedText,
    pub spans: Vec<RichSpan>,
    pub font_size: f32,
    pub default_style: TextWeightStyle,
    pub modifiers: ViewModifier,
}

impl RichText {
    /// Creates a [`RichText`] view from any text convertible into [`SharedText`].
    #[must_use]
    pub fn new(text: impl Into<SharedText>) -> Self {
        Self {
            text: text.into(),
            spans: Vec::new(),
            font_size: 14.0,
            default_style: TextWeightStyle::Sans,
            modifiers: ViewModifier::default(),
        }
    }

    /// Creates a [`RichText`] view directly from an [`astra_text::StyledText`] (e.g. Markdown output).
    #[must_use]
    pub fn from_styled(styled: &StyledText, theme: &ThemeTokens) -> Self {
        let fg = ColorRgba {
            r: theme.foreground.r,
            g: theme.foreground.g,
            b: theme.foreground.b,
            a: theme.foreground.a,
        };
        let accent = ColorRgba {
            r: theme.accent.r,
            g: theme.accent.g,
            b: theme.accent.b,
            a: theme.accent.a,
        };
        let code_bg = ColorRgba {
            r: fg.r,
            g: fg.g,
            b: fg.b,
            a: 0.12,
        };
        let mut out = Self::new(styled.text().to_owned());
        for sp in styled.spans() {
            let mut rs = RichSpan::new(sp.range.start, sp.range.end);
            if sp.style.code {
                rs = rs.code_pill(
                    sp.style
                        .bg_rgba
                        .map_or(code_bg, |[r, g, b, a]| ColorRgba { r, g, b, a }),
                    4.0,
                );
            } else if sp.style.bold {
                rs = rs.style(TextWeightStyle::SansBold);
            } else if sp.style.italic {
                rs = rs.style(TextWeightStyle::MonoItalic);
            }
            if let Some([r, g, b, a]) = sp.style.color_rgba {
                rs = rs.color(ColorRgba { r, g, b, a });
            } else if sp.style.link.is_some() {
                rs = rs.color(accent);
            }
            if let Some([r, g, b, a]) = sp.style.bg_rgba {
                if !sp.style.code {
                    rs = rs.background(ColorRgba { r, g, b, a });
                }
            }
            if sp.style.wavy_underline {
                rs = rs.wavy_underline(rs.color.unwrap_or(accent));
            } else if sp.style.underline {
                rs = rs.underline(rs.color);
            } else if sp.style.strikethrough {
                rs = rs.strikethrough(rs.color);
            }
            out.spans.push(rs);
        }
        out
    }

    #[must_use]
    pub fn font_size(mut self, px: f32) -> Self {
        self.font_size = px.max(8.0);
        self
    }

    #[must_use]
    pub fn default_style(mut self, style: TextWeightStyle) -> Self {
        self.default_style = style;
        self
    }

    #[must_use]
    pub fn span(mut self, span: RichSpan) -> Self {
        self.spans.push(span);
        self
    }

    #[must_use]
    pub fn spans(mut self, spans: impl IntoIterator<Item = RichSpan>) -> Self {
        self.spans.extend(spans);
        self
    }
}

/// Creates a declarative multi-span [`RichText`] view.
#[must_use]
pub fn rich_text(text: impl Into<SharedText>) -> RichText {
    RichText::new(text)
}

/// Creates a declarative [`RichText`] view from an [`astra_text::StyledText`] using `theme` defaults.
#[must_use]
pub fn rich_text_from_styled(styled: &StyledText, theme: &ThemeTokens) -> RichText {
    RichText::from_styled(styled, theme)
}

/// Byte-stable encoded specification stored on a `"RichText"` [`ViewNode`]'s `label`.
#[derive(Debug, Clone, PartialEq)]
pub struct RichTextSpec {
    pub text: SharedText,
    pub font_size: f32,
    pub default_style: TextWeightStyle,
    pub spans: Vec<RichSpan>,
}

fn style_to_code(s: TextWeightStyle) -> &'static str {
    match s {
        TextWeightStyle::Sans => "S",
        TextWeightStyle::SansMedium => "SM",
        TextWeightStyle::SansSemiBold => "SSB",
        TextWeightStyle::SansBold => "SB",
        TextWeightStyle::Mono => "M",
        TextWeightStyle::MonoBold => "MB",
        TextWeightStyle::MonoItalic => "MI",
        TextWeightStyle::Display => "D",
    }
}

fn code_to_style(code: &str) -> Option<TextWeightStyle> {
    match code {
        "S" => Some(TextWeightStyle::Sans),
        "SM" => Some(TextWeightStyle::SansMedium),
        "SSB" => Some(TextWeightStyle::SansSemiBold),
        "SB" => Some(TextWeightStyle::SansBold),
        "M" => Some(TextWeightStyle::Mono),
        "MB" => Some(TextWeightStyle::MonoBold),
        "MI" => Some(TextWeightStyle::MonoItalic),
        "D" => Some(TextWeightStyle::Display),
        _ => None,
    }
}

fn enc_color(c: Option<ColorRgba>) -> String {
    match c {
        Some(c) => format!("{:.4}:{:.4}:{:.4}:{:.4}", c.r, c.g, c.b, c.a),
        None => "-".to_owned(),
    }
}

fn dec_color(s: &str) -> Option<Option<ColorRgba>> {
    if s == "-" {
        return Some(None);
    }
    let mut it = s.split(':');
    Some(Some(ColorRgba {
        r: it.next()?.parse().ok()?,
        g: it.next()?.parse().ok()?,
        b: it.next()?.parse().ok()?,
        a: it.next()?.parse().ok()?,
    }))
}

impl RichTextSpec {
    /// Encodes this spec into a deterministic, length-prefixed string for [`ViewNode::label`].
    #[must_use]
    pub fn encode(&self) -> String {
        let mut out = format!(
            "RT;{:.1};{};{};{}",
            self.font_size,
            style_to_code(self.default_style),
            self.text.len(),
            self.spans.len()
        );
        for sp in &self.spans {
            let st = sp.style.map_or("-", style_to_code);
            let dec = match sp.decoration {
                TextDecoration::None => "0",
                TextDecoration::Underline => "1",
                TextDecoration::WavyUnderline => "2",
                TextDecoration::Strikethrough => "3",
            };
            out.push_str(&format!(
                ";{},{},{},{},{},{:.2},{},{}",
                sp.start,
                sp.end,
                st,
                enc_color(sp.color),
                enc_color(sp.background),
                sp.background_radius,
                dec,
                enc_color(sp.decoration_color),
            ));
        }
        out.push('\n');
        out.push_str(self.text.as_str());
        out
    }

    /// Decodes a [`RichTextSpec`] previously encoded by [`Self::encode`].
    #[must_use]
    pub fn decode(raw: &str) -> Option<Self> {
        let (header, body) = raw.split_once('\n')?;
        let mut fields = header.split(';');
        if fields.next()? != "RT" {
            return None;
        }
        let font_size: f32 = fields.next()?.parse().ok()?;
        let default_style = code_to_style(fields.next()?)?;
        let text_len: usize = fields.next()?.parse().ok()?;
        let span_count: usize = fields.next()?.parse().ok()?;
        if body.len() != text_len {
            return None;
        }
        let mut spans = Vec::with_capacity(span_count);
        for _ in 0..span_count {
            let entry = fields.next()?;
            let mut p = entry.split(',');
            let start = p.next()?.parse().ok()?;
            let end = p.next()?.parse().ok()?;
            let style = match p.next()? {
                "-" => None,
                code => Some(code_to_style(code)?),
            };
            let color = dec_color(p.next()?)?;
            let background = dec_color(p.next()?)?;
            let background_radius = p.next()?.parse().ok()?;
            let decoration = match p.next()? {
                "0" => TextDecoration::None,
                "1" => TextDecoration::Underline,
                "2" => TextDecoration::WavyUnderline,
                "3" => TextDecoration::Strikethrough,
                _ => return None,
            };
            let decoration_color = dec_color(p.next()?)?;
            spans.push(RichSpan {
                start,
                end,
                color,
                style,
                background,
                background_radius,
                decoration,
                decoration_color,
            });
        }
        Some(Self {
            text: SharedText::from(body.to_owned()),
            font_size,
            default_style,
            spans,
        })
    }
}

impl View for RichText {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let spec = RichTextSpec {
            text: self.text,
            font_size: self.font_size,
            default_style: self.default_style,
            spans: self.spans,
        };
        let mut modifiers = self.modifiers;
        if modifiers.font_size.is_none() {
            modifiers.font_size = Some(spec.font_size);
        }
        ViewNode {
            id,
            kind: "RichText".into(),
            label: Some(spec.encode().into()),
            spacing: 0.0,
            modifiers,
            children: Vec::new(),
        }
    }
}

fn to_font_style(s: TextWeightStyle) -> FontStyle {
    match s {
        TextWeightStyle::Sans => FontStyle::Sans,
        TextWeightStyle::SansMedium => FontStyle::SansMedium,
        TextWeightStyle::SansSemiBold => FontStyle::SansSemiBold,
        TextWeightStyle::SansBold => FontStyle::SansBold,
        TextWeightStyle::Mono => FontStyle::Mono,
        TextWeightStyle::MonoBold => FontStyle::MonoBold,
        TextWeightStyle::MonoItalic => FontStyle::MonoItalic,
        TextWeightStyle::Display => FontStyle::Display,
    }
}

/// Measures the intrinsic `(width, height)` of a `"RichText"` node.
pub(crate) fn measure_rich_text(
    raw_label: &str,
    line_height_override: Option<f32>,
    mut text_engine: Option<&mut TextEngine>,
) -> (f32, f32) {
    let Some(spec) = RichTextSpec::decode(raw_label) else {
        return (1.0, 18.0);
    };
    let lh = crate::measure::resolve_line_height(spec.font_size, line_height_override);
    let default_col = ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    let segs = resolve_rich_segments(
        spec.text.as_str(),
        spec.default_style,
        default_col,
        &spec.spans,
    );
    let mut total_w = 0.0_f32;
    for seg in segs {
        let pill_pad = if seg.background.is_some() && seg.background_radius > 0.0 {
            6.0
        } else {
            0.0
        };
        let w = crate::measure::measure_label_width(
            seg.slice,
            to_font_style(seg.style),
            spec.font_size,
            text_engine.as_deref_mut(),
        );
        total_w += w + pill_pad;
    }
    (total_w.max(1.0), lh)
}

/// Paints a `"RichText"` node as a single [`DrawCommand::RichTextRun`].
pub(crate) fn paint_rich_text(
    raw_label: &str,
    rect: Rect,
    default_color: ColorRgba,
    dl: &mut DisplayList,
) {
    let Some(spec) = RichTextSpec::decode(raw_label) else {
        return;
    };
    let line_h = spec.font_size * 1.32;
    let oy = rect.y + ((rect.height - line_h) * 0.5).max(0.0);
    dl.push(DrawCommand::RichTextRun {
        origin: (rect.x, oy),
        text: spec.text,
        font_size: spec.font_size,
        default_style: spec.default_style,
        default_color,
        spans: spec.spans,
    });
}

#[allow(dead_code)]
fn color_to_rgba(c: Color) -> ColorRgba {
    ColorRgba { r: c.r, g: c.g, b: c.b, a: c.a }
}
