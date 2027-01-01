//! Hybrid inline rich-text parser & caret-anchored trigger detector.
//!
//! Supports Notion/SiYuan/Logseq/Obsidian inline syntax (`**bold**`, `*italic*`,
//! `~~strike~~`, `==highlight==`, `` `code` ``, `$math$`, `[[Page]]`, `((12))`,
//! `#tag`, `@mention`) and caret triggers (`/`, `[[`, `((`, `#`, `@`).

use super::block_doc::BlockId;
use astra_style_layout::Color;

/// Inline rich-text mark parsed from a block's text content.
#[derive(Debug, Clone, PartialEq)]
pub enum InlineMark {
    Plain,
    Bold,
    Italic,
    Strike,
    Code,
    Highlight(Color),
    InlineMath,
    PageLink(String),
    BlockRef(BlockId),
    Tag(String),
    Mention(String),
}

/// One styled span inside a block's text, retaining raw byte offsets for Live Preview.
#[derive(Debug, Clone, PartialEq)]
pub struct InlineSpan {
    pub text: String,
    pub mark: InlineMark,
    pub raw_start: usize,
    pub raw_end: usize,
}

/// Caret-anchored trigger popup kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    Slash,
    PageLink,
    BlockRef,
    Tag,
    Mention,
}

/// Active trigger detected at the user's caret inside a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveTrigger {
    pub block_id: BlockId,
    pub kind: TriggerKind,
    pub query: String,
    pub start_byte: usize,
}

/// Detects an active caret-anchored trigger (`/`, `[[`, `((`, `#`, `@`) at `cursor_byte`.
#[must_use]
pub fn detect_active_trigger(
    block_id: BlockId,
    text: &str,
    cursor_byte: usize,
) -> Option<ActiveTrigger> {
    let end = cursor_byte.min(text.len());
    if !text.is_char_boundary(end) {
        return None;
    }
    let prefix = &text[..end];
    for (delim, kind) in [("[[", TriggerKind::PageLink), ("((", TriggerKind::BlockRef)] {
        if let Some(pos) = prefix.rfind(delim) {
            let after = &prefix[pos + delim.len()..];
            if !after.contains("]]") && !after.contains("))") && !after.contains('\n') {
                return Some(ActiveTrigger {
                    block_id,
                    kind,
                    query: after.to_string(),
                    start_byte: pos,
                });
            }
        }
    }
    let token_start = prefix
        .rfind(|c: char| c.is_whitespace())
        .map_or(0, |i| i + 1);
    let token = &prefix[token_start..];
    let (ch, kind) = match token.chars().next()? {
        '/' => ('/', TriggerKind::Slash),
        '#' => ('#', TriggerKind::Tag),
        '@' => ('@', TriggerKind::Mention),
        _ => return None,
    };
    Some(ActiveTrigger {
        block_id,
        kind,
        query: token[ch.len_utf8()..].to_string(),
        start_byte: token_start,
    })
}

/// Parses inline hybrid rich-text spans (`**bold**`, `*italic*`, `` `code` ``, `$math$`, `\(math\)`,
/// `[[Page]]`, `((12))`, `#tag`, `@mention`).
#[must_use]
pub fn parse_inline_spans(input: &str) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut plain_start = 0;

    let flush_plain = |spans: &mut Vec<InlineSpan>, start: usize, end: usize| {
        if end > start {
            spans.push(InlineSpan {
                text: input[start..end].to_string(),
                mark: InlineMark::Plain,
                raw_start: start,
                raw_end: end,
            });
        }
    };

    while i < bytes.len() {
        let rest = &input[i..];
        if rest.starts_with(r"\$") || rest.starts_with(r"\\") {
            i += 2;
            continue;
        }
        if let Some((span, next_i)) = try_delim(rest, i, "[[", "]]", |s| {
            InlineMark::PageLink(s.to_string())
        })
        .or_else(|| {
            try_delim(rest, i, "((", "))", |s| {
                InlineMark::BlockRef(BlockId(s.parse().unwrap_or(0)))
            })
        })
        .or_else(|| try_delim(rest, i, "**", "**", |_| InlineMark::Bold))
        .or_else(|| try_delim(rest, i, "~~", "~~", |_| InlineMark::Strike))
        .or_else(|| {
            try_delim(rest, i, "==", "==", |_| {
                InlineMark::Highlight(Color::rgba(0.98, 0.88, 0.35, 0.42))
            })
        })
        .or_else(|| try_delim(rest, i, "`", "`", |_| InlineMark::Code))
        .or_else(|| try_math(rest, i))
        .or_else(|| try_delim(rest, i, "*", "*", |_| InlineMark::Italic))
        {
            flush_plain(&mut spans, plain_start, i);
            spans.push(span);
            i = next_i;
            plain_start = i;
            continue;
        }
        if (bytes[i] == b'#' || bytes[i] == b'@')
            && (i == 0 || bytes[i - 1].is_ascii_whitespace())
        {
            let is_tag = bytes[i] == b'#';
            let mut j = i + 1;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric()
                    || bytes[j] == b'_'
                    || bytes[j] == b'-'
                    || bytes[j] == b'/')
            {
                j += 1;
            }
            if j > i + 1 {
                flush_plain(&mut spans, plain_start, i);
                let name = input[i + 1..j].to_string();
                let mark = if is_tag {
                    InlineMark::Tag(name)
                } else {
                    InlineMark::Mention(name)
                };
                spans.push(InlineSpan {
                    text: input[i..j].to_string(),
                    mark,
                    raw_start: i,
                    raw_end: j,
                });
                i = j;
                plain_start = i;
                continue;
            }
        }
        i += input[i..].chars().next().map_or(1, char::len_utf8);
    }
    flush_plain(&mut spans, plain_start, bytes.len());
    spans
}

fn try_math(rest: &str, base: usize) -> Option<(InlineSpan, usize)> {
    use crate::math::oxitex::{Lexer, TokenKind};

    let (open, close) = [("$$", "$$"), ("$", "$"), (r"\(", r"\)"), (r"\[", r"\]")]
        .into_iter()
        .find(|(open, _)| rest.starts_with(open))?;
    let body = &rest[open.len()..];
    // The lexer treats escaped dollars, comments and verbatim text as whole
    // tokens. A dollar inside a text group may start another math subtree.
    let mut depth = 0_usize;
    for token in Lexer::new(body) {
        let end = token.span().start;
        if depth == 0 && body[end..].starts_with(close) {
            if end == 0 {
                return None;
            }
            let raw_end = base + open.len() + end + close.len();
            let span = InlineSpan {
                text: body[..end].to_owned(),
                mark: InlineMark::InlineMath,
                raw_start: base,
                raw_end,
            };
            return Some((span, raw_end));
        }
        match token.kind {
            TokenKind::Char('{') => depth += 1,
            TokenKind::Char('}') => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn try_delim<F: FnOnce(&str) -> InlineMark>(
    rest: &str,
    base: usize,
    open: &str,
    close: &str,
    make_mark: F,
) -> Option<(InlineSpan, usize)> {
    let body = rest.strip_prefix(open)?;
    let end = body.find(close)?;
    if end == 0 {
        return None;
    }
    let inner = &body[..end];
    let total = open.len() + end + close.len();
    Some((
        InlineSpan {
            text: inner.to_string(),
            mark: make_mark(inner),
            raw_start: base,
            raw_end: base + total,
        },
        base + total,
    ))
}
