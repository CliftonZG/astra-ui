//! Pure-`proc_macro` compile-time XOR string masking (zero external dependencies).

/// Parses a Rust string literal token representation (`"..."` or `r#"..."#`) into UTF-8 bytes.
pub(crate) fn parse_string_literal(raw: &str) -> Result<Vec<u8>, String> {
    if let Some(body) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return unescape_string(body);
    }
    if let Some(rest) = raw.strip_prefix('r') {
        let hashes = rest.bytes().take_while(|&b| b == b'#').count();
        let after = &rest[hashes..];
        let closing = format!("\"{}", "#".repeat(hashes));
        if let Some(inner) = after.strip_prefix('"').and_then(|s| s.strip_suffix(&closing)) {
            return Ok(inner.as_bytes().to_vec());
        }
    }
    Err("expected a string literal".to_owned())
}

fn unescape_string(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            continue;
        }
        let esc = chars.next().ok_or_else(|| "trailing backslash".to_owned())?;
        match esc {
            'n' => out.push(b'\n'),
            'r' => out.push(b'\r'),
            't' => out.push(b'\t'),
            '\\' => out.push(b'\\'),
            '"' => out.push(b'"'),
            '\'' => out.push(b'\''),
            '0' => out.push(0),
            '\n' => {
                while matches!(chars.peek(), Some(' ' | '\t' | '\n' | '\r')) {
                    chars.next();
                }
            }
            'x' => {
                let hi = chars.next().ok_or_else(|| "incomplete \\x escape".to_owned())?;
                let lo = chars.next().ok_or_else(|| "incomplete \\x escape".to_owned())?;
                let byte = u8::from_str_radix(&format!("{hi}{lo}"), 16)
                    .map_err(|_| "invalid \\x hex escape".to_owned())?;
                out.push(byte);
            }
            'u' => {
                if chars.next() != Some('{') {
                    return Err("expected '{' after \\u".to_owned());
                }
                let mut hex = String::new();
                loop {
                    let c = chars.next().ok_or_else(|| "unterminated \\u{...}".to_owned())?;
                    if c == '}' {
                        break;
                    }
                    hex.push(c);
                }
                let code = u32::from_str_radix(&hex, 16)
                    .map_err(|_| "invalid \\u hex escape".to_owned())?;
                let ch = char::from_u32(code)
                    .ok_or_else(|| "invalid Unicode scalar in \\u{...}".to_owned())?;
                let mut buf = [0u8; 4];
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
            other => return Err(format!("unsupported escape sequence '\\{other}'")),
        }
    }
    Ok(out)
}

/// Deterministic FNV-1a-derived 8-byte key so different call sites use different masks.
pub(crate) fn derive_key(bytes: &[u8], salt: &str) -> [u8; 8] {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in salt.as_bytes().iter().chain(bytes.iter()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h.to_le_bytes()
}

/// Masks `input` with the same repeating keystream + index mix used at runtime decode time.
pub(crate) fn mask_bytes(input: &[u8], key: &[u8]) -> Vec<u8> {
    input
        .iter()
        .enumerate()
        .map(|(i, &b)| b ^ key[i % key.len()] ^ ((i.wrapping_mul(37)) as u8))
        .collect()
}

pub(crate) fn format_byte_array(bytes: &[u8]) -> String {
    let mut s = String::from("[");
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        s.push_str(&format!("{b}u8"));
    }
    s.push(']');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_escaped_and_raw_string_literals() {
        assert_eq!(parse_string_literal(r#""hello\nworld""#).unwrap(), b"hello\nworld");
        assert_eq!(parse_string_literal(r##"r#"a\b"c"#"##).unwrap(), br#"a\b"c"#);
        assert_eq!(parse_string_literal(r#""\u{1F512}""#).unwrap(), "🔒".as_bytes());
    }

    #[test]
    fn mask_is_involution_and_hides_plaintext() {
        let plain = b"https://api.example.com/v1/license";
        let key = derive_key(plain, "site:42");
        let masked = mask_bytes(plain, &key);
        assert_ne!(&masked, plain);
        assert_eq!(mask_bytes(&masked, &key), plain);
    }
}
