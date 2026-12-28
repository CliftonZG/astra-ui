//! GUI-side rich knowledge blocks:
//! - Lightweight TeX math layout box preview (`parse_math_preview`, `paint_math_box`)
//! - OCP `SyntaxHighlighter` + syntax-highlighted code block GUI (`code_block_view`)
//! - PDF page + bidirectional `((pdf-highlight))` overlay (`PdfAnnotationOverlay`)
//! - Spaced-Repetition Flashcard GUI with cloze reveal & SM-2 interval preview

use super::block_doc::BlockId;
use crate::ui::{button, container, hstack, text, vstack};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};

// ---------------------------------------------------------------------------
// 1. TeX Math Layout Preview
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MathBox {
    Text(String),
    Fraction { num: String, den: String },
    Sqrt(String),
    Row(Vec<MathBox>),
}

/// Converts a common TeX subset (`\frac{a}{b}`, `\sqrt{x}`, Greek symbols) into visual boxes.
#[must_use]
pub fn parse_math_preview(tex: &str) -> MathBox {
    let cleaned = tex
        .replace("\\alpha", "α")
        .replace("\\beta", "β")
        .replace("\\gamma", "γ")
        .replace("\\delta", "δ")
        .replace("\\theta", "θ")
        .replace("\\lambda", "λ")
        .replace("\\pi", "π")
        .replace("\\sigma", "σ")
        .replace("\\omega", "ω")
        .replace("\\sum", "∑")
        .replace("\\int", "∫")
        .replace("\\infty", "∞")
        .replace("\\pm", "±")
        .replace("\\times", "×")
        .replace("\\le", "≤")
        .replace("\\ge", "≥")
        .replace("\\neq", "≠");

    if let Some(rest) = cleaned.trim().strip_prefix("\\frac{") {
        if let Some((num, after_num)) = rest.split_once("}{") {
            if let Some(den) = after_num.strip_suffix('}') {
                return MathBox::Fraction {
                    num: num.to_string(),
                    den: den.to_string(),
                };
            }
        }
    }
    if let Some(rest) = cleaned.trim().strip_prefix("\\sqrt{") {
        if let Some(inner) = rest.strip_suffix('}') {
            return MathBox::Sqrt(inner.to_string());
        }
    }
    MathBox::Text(cleaned)
}

pub fn paint_math_box(ctx: &mut DrawCtx<'_>, mbox: &MathBox, x: f32, y: f32, theme: &ThemeTokens) {
    match mbox {
        MathBox::Fraction { num, den } => {
            let w = ((num.len().max(den.len()) as f32) * 9.0 + 16.0).max(40.0);
            ctx.text(x, y, w, 18.0, num.clone(), 14.0, theme.foreground);
            ctx.line(x, y + 20.0, x + w, y + 20.0, 1.5, theme.foreground);
            ctx.text(x, y + 23.0, w, 18.0, den.clone(), 14.0, theme.foreground);
        }
        MathBox::Sqrt(inner) => {
            let w = (inner.len() as f32 * 9.0 + 24.0).max(48.0);
            ctx.text(x, y + 4.0, w, 20.0, format!("√({inner})"), 15.0, theme.foreground);
        }
        MathBox::Text(s) => {
            ctx.text(x, y + 4.0, 260.0, 20.0, s.clone(), 15.0, theme.foreground);
        }
        MathBox::Row(items) => {
            let mut cursor_x = x;
            for item in items {
                paint_math_box(ctx, item, cursor_x, y, theme);
                cursor_x += 72.0;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 2. OCP Syntax Highlighter & Code Block View
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    StringLit,
    Comment,
    Number,
    TypeName,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeToken {
    pub text: String,
    pub kind: TokenKind,
}

/// Open/Closed strategy trait for plugging in custom syntax highlighters (e.g. Tree-sitter).
pub trait SyntaxHighlighter: Send + Sync {
    fn tokenize(&self, language: &str, line: &str) -> Vec<CodeToken>;
}

#[derive(Debug, Default)]
pub struct DefaultCodeHighlighter;

impl SyntaxHighlighter for DefaultCodeHighlighter {
    fn tokenize(&self, _language: &str, line: &str) -> Vec<CodeToken> {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with('#') || trimmed.starts_with("--") {
            return vec![CodeToken {
                text: line.to_string(),
                kind: TokenKind::Comment,
            }];
        }
        let keywords = [
            "fn", "let", "mut", "pub", "struct", "enum", "impl", "trait", "for", "if", "else",
            "match", "return", "def", "class", "import", "const", "async", "await", "SELECT",
            "FROM", "WHERE",
        ];
        let mut out = Vec::new();
        for word in line.split_inclusive(|c: char| c.is_whitespace() || "(){}[],;:.=".contains(c)) {
            let core = word.trim_end_matches(|c: char| c.is_whitespace() || "(){}[],;:.=".contains(c));
            let kind = if core.starts_with('"') || core.starts_with('\'') {
                TokenKind::StringLit
            } else if keywords.contains(&core) {
                TokenKind::Keyword
            } else if !core.is_empty() && core.chars().all(|c| c.is_ascii_digit() || c == '.') {
                TokenKind::Number
            } else if core.chars().next().is_some_and(char::is_uppercase) {
                TokenKind::TypeName
            } else {
                TokenKind::Plain
            };
            out.push(CodeToken {
                text: word.to_string(),
                kind,
            });
        }
        out
    }
}

/// Renders a syntax-highlighted code block with line numbers and language badge.
#[must_use]
pub fn code_block_view(
    language: &str,
    code: &str,
    highlighter: &dyn SyntaxHighlighter,
    theme: &ThemeTokens,
) -> ViewNode {
    let mut root = vstack(4.0).push(
        hstack(8.0)
            .push(text(language.to_ascii_uppercase()).font_size(10.0))
            .push(button("Copy").style(ButtonStyle::Ghost)),
    );
    for (idx, line) in code.lines().enumerate() {
        let mut row = hstack(2.0).push(text(format!("{:>3} ", idx + 1)).font_size(11.0));
        for tok in highlighter.tokenize(language, line) {
            row = row.push(text(tok.text).font_size(12.0));
        }
        root = root.push(row);
    }
    let mut next_id = 1u64;
    container(root)
        .pad(10.0)
        .rounded(8.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

// ---------------------------------------------------------------------------
// 3. PDF Bidirectional Highlight Annotation Overlay
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct PdfHighlightRect {
    pub id: u64,
    pub page_index: usize,
    pub rect: Rect,
    pub color: Color,
    pub linked_block: BlockId,
    pub excerpt: String,
}

#[derive(Debug, Clone, Default)]
pub struct PdfAnnotationOverlay {
    pub page_index: usize,
    pub highlights: Vec<PdfHighlightRect>,
    pub active_highlight: Option<u64>,
    next_id: u64,
}

impl PdfAnnotationOverlay {
    pub fn add_highlight(
        &mut self,
        page_index: usize,
        rect: Rect,
        color: Color,
        linked_block: BlockId,
        excerpt: impl Into<String>,
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.highlights.push(PdfHighlightRect {
            id,
            page_index,
            rect,
            color,
            linked_block,
            excerpt: excerpt.into(),
        });
        id
    }

    #[must_use]
    pub fn hit_test(&self, page_index: usize, x: f32, y: f32) -> Option<&PdfHighlightRect> {
        self.highlights.iter().rev().find(|h| {
            h.page_index == page_index
                && x >= h.rect.x
                && x <= h.rect.x + h.rect.width
                && y >= h.rect.y
                && y <= h.rect.y + h.rect.height
        })
    }

    pub fn paint(&self, ctx: &mut DrawCtx<'_>) {
        for h in &self.highlights {
            if h.page_index != self.page_index {
                continue;
            }
            let alpha = if self.active_highlight == Some(h.id) { 0.52 } else { 0.28 };
            ctx.rounded_rect(
                h.rect.x,
                h.rect.y,
                h.rect.width,
                h.rect.height,
                3.0,
                Color::rgba(h.color.r, h.color.g, h.color.b, alpha),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 4. Spaced Repetition Flashcard Review GUI
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewRating {
    Again,
    Hard,
    Good,
    Easy,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FlashcardCard {
    pub source_block: BlockId,
    pub front: String,
    pub back: String,
    pub interval_days: u32,
    pub ease_factor: f32,
}

impl FlashcardCard {
    #[must_use]
    pub fn from_cloze(source_block: BlockId, text: &str) -> Option<Self> {
        let start = text.find("{{")?;
        let end = text[start + 2..].find("}}")? + start + 2;
        let answer = text[start + 2..end].to_string();
        let front = format!("{}[...]{}", &text[..start], &text[end + 2..]);
        Some(Self {
            source_block,
            front,
            back: answer,
            interval_days: 1,
            ease_factor: 2.5,
        })
    }

    #[must_use]
    pub fn preview_next_days(&self, rating: ReviewRating) -> u32 {
        match rating {
            ReviewRating::Again => 1,
            ReviewRating::Hard => ((self.interval_days as f32) * 1.2).round().max(1.0) as u32,
            ReviewRating::Good => ((self.interval_days as f32) * self.ease_factor).round().max(2.0) as u32,
            ReviewRating::Easy => ((self.interval_days as f32) * self.ease_factor * 1.3).round().max(4.0) as u32,
        }
    }

    pub fn apply_rating(&mut self, rating: ReviewRating) {
        self.interval_days = self.preview_next_days(rating);
        self.ease_factor = match rating {
            ReviewRating::Again => (self.ease_factor - 0.2).max(1.3),
            ReviewRating::Hard => (self.ease_factor - 0.1).max(1.3),
            ReviewRating::Good => self.ease_factor,
            ReviewRating::Easy => (self.ease_factor + 0.15).min(3.5),
        };
    }
}

#[must_use]
pub fn flashcard_review_view(
    card: &FlashcardCard,
    revealed: bool,
    remaining: usize,
    theme: &ThemeTokens,
) -> ViewNode {
    let mut body = vstack(12.0)
        .push(text(format!("Flashcard Review • {remaining} remaining")).font_size(11.0))
        .push(text(&card.front).font_size(18.0));

    if revealed {
        body = body
            .push(
                container(text(&card.back).font_size(16.0))
                    .pad(10.0)
                    .rounded(8.0)
                    .background(theme.background),
            )
            .push(
                hstack(8.0)
                    .push(button(format!("Again ({}d)", card.preview_next_days(ReviewRating::Again))).style(ButtonStyle::Destructive))
                    .push(button(format!("Hard ({}d)", card.preview_next_days(ReviewRating::Hard))).style(ButtonStyle::Secondary))
                    .push(button(format!("Good ({}d)", card.preview_next_days(ReviewRating::Good))).style(ButtonStyle::Primary))
                    .push(button(format!("Easy ({}d)", card.preview_next_days(ReviewRating::Easy))).style(ButtonStyle::Secondary)),
            );
    } else {
        body = body.push(button("Show Answer").style(ButtonStyle::Primary));
    }

    let mut next_id = 1u64;
    container(body)
        .pad(16.0)
        .rounded(12.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::DisplayList;

    #[test]
    fn math_code_pdf_overlay_and_flashcard_gui() {
        let theme = ThemeTokens::dark();
        let frac = parse_math_preview("\\frac{\\alpha + 1}{\\beta}");
        assert_eq!(
            frac,
            MathBox::Fraction { num: "α + 1".into(), den: "β".into() }
        );

        let mut pdf = PdfAnnotationOverlay::default();
        let hid = pdf.add_highlight(
            0,
            Rect::new(20.0, 30.0, 100.0, 20.0),
            Color::rgba(0.98, 0.85, 0.25, 1.0),
            BlockId(7),
            "Key theorem",
        );
        assert_eq!(pdf.hit_test(0, 50.0, 40.0).map(|h| h.id), Some(hid));

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 300.0, 120.0), &mut dl, None);
            paint_math_box(&mut ctx, &frac, 10.0, 10.0, &theme);
            pdf.paint(&mut ctx);
        }
        assert!(!dl.is_empty());

        let hl = DefaultCodeHighlighter;
        let tokens = hl.tokenize("rust", "pub fn main() { let x = 42; }");
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Keyword));
        assert!(tokens.iter().any(|t| t.kind == TokenKind::Number));
        let _code_v = code_block_view("rust", "pub fn main() {}", &hl, &theme);

        let mut card = FlashcardCard::from_cloze(BlockId(9), "Rust ensures {{memory safety}} at compile time.").unwrap();
        assert_eq!(card.front, "Rust ensures [...] at compile time.");
        assert_eq!(card.back, "memory safety");
        card.apply_rating(ReviewRating::Good);
        assert!(card.interval_days >= 2);
        let _fc_v = flashcard_review_view(&card, true, 4, &theme);
    }
}
