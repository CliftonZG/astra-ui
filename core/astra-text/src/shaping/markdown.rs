//! Minimal dependency-free Markdown block/inline parser producing [`StyledText`] blocks.
//!
//! Supports headings, paragraphs, fenced code blocks, bullet/ordered list items, rules,
//! and inline `**bold**`, `*italic*`, and `[text](url)` links.

use crate::styled_text::{SpanStyle, StyledText};

/// Parsed Markdown block.
#[derive(Debug, Clone, PartialEq)]
pub enum MdBlock {
    Heading {
        level: u8,
        text: StyledText,
    },
    Paragraph(StyledText),
    CodeBlock {
        lang: String,
        code: String,
    },
    ListItem {
        ordered: Option<u32>,
        text: StyledText,
    },
    Rule,
}

fn flush(out: StyledText, plain: &mut String) -> StyledText {
    if plain.is_empty() {
        return out;
    }
    let out = out.push(plain);
    plain.clear();
    out
}

/// Parses inline emphasis and links into a [`StyledText`].
#[must_use]
pub fn parse_inline(s: &str) -> StyledText {
    let mut out = StyledText::new();
    let mut plain = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('`') {
            if let Some(end) = r.find('`').filter(|&e| e > 0) {
                out = flush(out, &mut plain).code(&r[..end]);
                rest = &r[end + 1..];
                continue;
            }
        }
        if let Some(r) = rest.strip_prefix("**") {
            if let Some(end) = r.find("**").filter(|&e| e > 0) {
                out = flush(out, &mut plain).bold(&r[..end]);
                rest = &r[end + 2..];
                continue;
            }
        }
        if let Some(r) = rest.strip_prefix('*') {
            if let Some(end) = r.find('*').filter(|&e| e > 0) {
                let style = SpanStyle {
                    italic: true,
                    ..SpanStyle::default()
                };
                out = flush(out, &mut plain).push_styled(&r[..end], style);
                rest = &r[end + 1..];
                continue;
            }
        }
        if rest.starts_with('[') {
            if let Some(close) = rest.find("](") {
                if let Some(paren) = rest[close + 2..].find(')') {
                    let url = &rest[close + 2..close + 2 + paren];
                    out = flush(out, &mut plain).link(&rest[1..close], url);
                    rest = &rest[close + 3 + paren..];
                    continue;
                }
            }
        }
        let Some(ch) = rest.chars().next() else { break };
        plain.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    flush(out, &mut plain)
}

fn ordered_prefix(line: &str) -> Option<(u32, &str)> {
    let dot = line.find(". ")?;
    let n = line[..dot].parse::<u32>().ok()?;
    Some((n, &line[dot + 2..]))
}

/// Parses a Markdown document into ordered [`MdBlock`]s.
#[must_use]
pub fn parse_markdown(src: &str) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let mut lines = src.lines();

    fn end_para(para: &mut Vec<&str>, blocks: &mut Vec<MdBlock>) {
        if !para.is_empty() {
            blocks.push(MdBlock::Paragraph(parse_inline(&para.join(" "))));
            para.clear();
        }
    }

    while let Some(raw) = lines.next() {
        let line = raw.trim_end();
        let trimmed = line.trim_start();
        if let Some(lang) = trimmed.strip_prefix("```") {
            end_para(&mut para, &mut blocks);
            let mut code = String::new();
            for l in lines.by_ref() {
                if l.trim_start().starts_with("```") {
                    break;
                }
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(l);
            }
            blocks.push(MdBlock::CodeBlock {
                lang: lang.trim().to_string(),
                code,
            });
        } else if trimmed.is_empty() {
            end_para(&mut para, &mut blocks);
        } else if trimmed == "---" || trimmed == "***" {
            end_para(&mut para, &mut blocks);
            blocks.push(MdBlock::Rule);
        } else if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|&c| c == '#').count();
            if (1..=6).contains(&level) && trimmed[level..].starts_with(' ') {
                end_para(&mut para, &mut blocks);
                blocks.push(MdBlock::Heading {
                    level: level as u8,
                    text: parse_inline(trimmed[level..].trim()),
                });
            } else {
                para.push(trimmed);
            }
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            end_para(&mut para, &mut blocks);
            blocks.push(MdBlock::ListItem {
                ordered: None,
                text: parse_inline(item),
            });
        } else if let Some((n, item)) = ordered_prefix(trimmed) {
            end_para(&mut para, &mut blocks);
            blocks.push(MdBlock::ListItem {
                ordered: Some(n),
                text: parse_inline(item),
            });
        } else {
            para.push(trimmed);
        }
    }
    end_para(&mut para, &mut blocks);
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_parses_blocks_and_inline_styles() {
        let md = "# Title\nSome **bold**, *it*, `code` [docs](https://x.io)\ncontinues\n\n- one\n2. two\n```rust\nlet a = 1;\n```\n---";
        let b = parse_markdown(md);
        assert_eq!(b.len(), 6);
        assert!(matches!(&b[0], MdBlock::Heading { level: 1, text } if text.text() == "Title"));
        let MdBlock::Paragraph(p) = &b[1] else {
            panic!("paragraph")
        };
        assert_eq!(p.text(), "Some bold, it, code docs continues");
        assert!(p.style_at(6).is_some_and(|s| s.bold));
        assert!(p.style_at(11).is_some_and(|s| s.italic));
        assert!(p.style_at(16).is_some_and(|s| s.code));
        assert_eq!(p.link_at(21), Some("https://x.io"));
        assert!(matches!(&b[2], MdBlock::ListItem { ordered: None, .. }));
        assert!(matches!(
            &b[3],
            MdBlock::ListItem {
                ordered: Some(2),
                ..
            }
        ));
        assert_eq!(
            b[4],
            MdBlock::CodeBlock {
                lang: "rust".into(),
                code: "let a = 1;".into()
            }
        );
        assert_eq!(b[5], MdBlock::Rule);
    }
}
