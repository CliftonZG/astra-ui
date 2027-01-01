//! Compatibility for the original preview API. New views can use `math(source)`.

use crate::math::oxitex::{registry, Lexer, Node, NodeKind, TokenKind};
use crate::math::{math, paint_layout, renderer};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::ThemeTokens;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MathBox {
    Text(String),
    Fraction { num: String, den: String },
    Sqrt(String),
    Row(Vec<MathBox>),
}

/// Preserve the simple fraction and square-root cases, retaining complete TeX
/// source for all other expressions so macros and nested structures stay intact.
#[must_use]
pub fn parse_math_preview(tex: &str) -> MathBox {
    let nodes = match renderer::parse(tex) {
        Ok(nodes) => nodes,
        Err(_) => return MathBox::Text(tex.to_owned()),
    };
    if let [node] = nodes.as_slice() {
        if node.try_source(tex) == Some(tex.trim()) {
            match &node.kind {
                NodeKind::Fraction {
                    command: "frac",
                    numerator,
                    denominator,
                } => {
                    return MathBox::Fraction {
                        num: argument(tex, numerator),
                        den: argument(tex, denominator),
                    };
                }
                NodeKind::Root {
                    index: None,
                    radicand,
                } => {
                    return MathBox::Sqrt(argument(tex, radicand));
                }
                _ => {}
            }
        }
    }
    MathBox::Text(simple_symbols(tex))
}

fn argument(source: &str, node: &Node<'_>) -> String {
    let raw = node.source(source);
    let inner = raw.strip_prefix('{').and_then(|s| s.strip_suffix('}'));
    simple_symbols(inner.unwrap_or(raw))
}

// Preserve the public preview's readable Greek letters and spacing. Only
// substitute whole symbol tokens, leaving structured expressions to OxiTeX.
fn simple_symbols(source: &str) -> String {
    let mut out = String::new();
    for token in Lexer::new(source) {
        if let TokenKind::Control(name) = token.kind {
            let Some(c) = registry::glyph(name).filter(|c| !c.is_ascii()) else {
                return source.to_owned();
            };
            out.push(c);
        } else {
            out.push_str(token.text());
        }
    }
    out
}

impl MathBox {
    fn source(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Fraction { num, den } => format!(r"\frac{{{num}}}{{{den}}}"),
            Self::Sqrt(body) => format!(r"\sqrt{{{body}}}"),
            Self::Row(items) => items.iter().map(Self::source).collect::<Vec<_>>().join(" "),
        }
    }
}

/// Typeset the entire row on one baseline at canvas-local `(x, y)`.
pub fn paint_math_box(ctx: &mut DrawCtx<'_>, mbox: &MathBox, x: f32, y: f32, theme: &ThemeTokens) {
    let source = mbox.source();
    match math(&source).font_size(16.0).layout() {
        Ok(layout) => paint_layout(ctx, &layout, x, y, theme.foreground),
        Err(_) => ctx.text(
            x,
            y,
            (ctx.rect.width - x).max(1.0),
            20.0,
            source,
            16.0,
            theme.foreground,
        ),
    }
}
