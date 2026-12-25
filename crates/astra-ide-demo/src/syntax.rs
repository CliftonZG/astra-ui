//! Lightweight single-line syntax tokenizer for Rust, Swift, Kotlin, WGSL, TOML, JSON, and Markdown.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    StringLit,
    Comment,
    TypeName,
    Number,
    MacroOrAttr,
}

const KEYWORDS: &[&str] = &[
    "fn",
    "pub",
    "use",
    "mod",
    "impl",
    "trait",
    "struct",
    "enum",
    "let",
    "mut",
    "const",
    "if",
    "else",
    "match",
    "for",
    "while",
    "loop",
    "in",
    "return",
    "where",
    "async",
    "await",
    "move",
    "true",
    "false",
    "self",
    "Self",
    "crate",
    "super",
    "as",
    "ref",
    "extern",
    "type",
    "func",
    "var",
    "import",
    "class",
    "protocol",
    "extension",
    "guard",
    "switch",
    "case",
    "default",
    "private",
    "public",
    "internal",
    "fun",
    "val",
    "object",
    "package",
    "override",
    "null",
    "nil",
];

/// Splits a single line into colored token slices covering the full line verbatim.
pub fn tokenize_line<'a>(line: &'a str, ext: &str) -> Vec<(&'a str, TokenKind)> {
    let mut out = Vec::new();
    let trimmed = line.trim_start();
    let is_hash_comment = matches!(ext, "toml" | "py" | "sh" | "yml" | "yaml");

    if ext == "md" && trimmed.starts_with('#') {
        out.push((line, TokenKind::Keyword));
        return out;
    }

    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        // Line comments
        if (b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/')
            || (is_hash_comment && b == b'#')
        {
            out.push((&line[i..], TokenKind::Comment));
            break;
        }
        // String literal
        if b == b'"' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                i += 1;
                if bytes[i - 1] == b'"' {
                    break;
                }
            }
            out.push((&line[start..i], TokenKind::StringLit));
            continue;
        }
        // Attribute / decorator
        if b == b'@' || (ext == "rs" && b == b'#' && i + 1 < bytes.len() && bytes[i + 1] == b'[') {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push((&line[start..i], TokenKind::MacroOrAttr));
            continue;
        }
        // Number literal
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            out.push((&line[start..i], TokenKind::Number));
            continue;
        }
        // Identifier / keyword / type / macro
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &line[start..i];
            if i < bytes.len() && bytes[i] == b'!' {
                i += 1;
                out.push((&line[start..i], TokenKind::MacroOrAttr));
            } else if KEYWORDS.contains(&ident) {
                out.push((ident, TokenKind::Keyword));
            } else if ident.bytes().next().is_some_and(|c| c.is_ascii_uppercase()) {
                out.push((ident, TokenKind::TypeName));
            } else {
                out.push((ident, TokenKind::Plain));
            }
            continue;
        }
        // Contiguous punctuation / whitespace
        let start = i;
        let ch_len = line[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
        out.push((&line[start..i], TokenKind::Plain));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_rust_keywords_strings_and_comments() {
        let toks = tokenize_line("pub fn hi() { println!(\"ok\"); } // note", "rs");
        assert!(toks
            .iter()
            .any(|&(t, k)| t == "pub" && k == TokenKind::Keyword));
        assert!(toks
            .iter()
            .any(|&(t, k)| t == "println!" && k == TokenKind::MacroOrAttr));
        assert!(toks
            .iter()
            .any(|&(t, k)| t == "\"ok\"" && k == TokenKind::StringLit));
        assert!(toks
            .iter()
            .any(|&(t, k)| t == "// note" && k == TokenKind::Comment));
    }
}
