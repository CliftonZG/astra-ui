//! Versioned key-value snapshot container for crash recovery and hot-restart state restoration.

use std::collections::BTreeMap;

/// Serializable bag of named string entries tagged with a schema version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateSnapshot {
    pub schema_version: u32,
    pub entries: BTreeMap<String, String>,
}

impl StateSnapshot {
    #[must_use]
    pub fn new(schema_version: u32) -> Self {
        Self {
            schema_version,
            entries: BTreeMap::new(),
        }
    }

    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.entries.insert(key.into(), value.into());
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// Encodes the snapshot to a compact JSON object without external serialization deps.
    pub fn to_json(&self) -> Result<String, String> {
        let mut out = format!("{{\"schema_version\":{},\"entries\":{{", self.schema_version);
        for (i, (k, v)) in self.entries.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(&mut out, k);
            out.push(':');
            push_json_str(&mut out, v);
        }
        out.push_str("}}");
        Ok(out)
    }

    /// Restores a snapshot only when its schema version matches `expected_version`.
    #[must_use]
    pub fn from_json_checked(raw: &str, expected_version: u32) -> Option<Self> {
        let mut p = JsonCursor::new(raw);
        p.expect_char('{')?;
        let mut schema_version: Option<u32> = None;
        let mut entries = BTreeMap::new();
        loop {
            p.skip_ws();
            if p.eat_char('}') {
                break;
            }
            let key = p.parse_str()?;
            p.expect_char(':')?;
            match key.as_str() {
                "schema_version" => schema_version = Some(p.parse_u32()?),
                "entries" => {
                    p.expect_char('{')?;
                    loop {
                        p.skip_ws();
                        if p.eat_char('}') {
                            break;
                        }
                        let ek = p.parse_str()?;
                        p.expect_char(':')?;
                        let ev = p.parse_str()?;
                        entries.insert(ek, ev);
                        p.skip_ws();
                        if !p.eat_char(',') {
                            p.expect_char('}')?;
                            break;
                        }
                    }
                }
                _ => return None,
            }
            p.skip_ws();
            if !p.eat_char(',') {
                p.expect_char('}')?;
                break;
            }
        }
        let ver = schema_version?;
        (ver == expected_version).then_some(Self {
            schema_version: ver,
            entries,
        })
    }
}

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
}

struct JsonCursor<'a> {
    rest: &'a str,
}

impl<'a> JsonCursor<'a> {
    fn new(rest: &'a str) -> Self {
        Self { rest }
    }

    fn skip_ws(&mut self) {
        self.rest = self.rest.trim_start();
    }

    fn eat_char(&mut self, expected: char) -> bool {
        if let Some(next) = self.rest.strip_prefix(expected) {
            self.rest = next;
            true
        } else {
            false
        }
    }

    fn expect_char(&mut self, expected: char) -> Option<()> {
        self.skip_ws();
        self.eat_char(expected).then_some(())
    }

    fn parse_u32(&mut self) -> Option<u32> {
        self.skip_ws();
        let len = self.rest.bytes().take_while(u8::is_ascii_digit).count();
        if len == 0 {
            return None;
        }
        let (num, tail) = self.rest.split_at(len);
        self.rest = tail;
        num.parse().ok()
    }

    fn parse_str(&mut self) -> Option<String> {
        self.expect_char('"')?;
        let mut out = String::new();
        let mut chars = self.rest.char_indices();
        while let Some((idx, ch)) = chars.next() {
            match ch {
                '"' => {
                    self.rest = &self.rest[idx + 1..];
                    return Some(out);
                }
                '\\' => {
                    let (_, esc) = chars.next()?;
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        _ => return None,
                    }
                }
                c => out.push(c),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_rejects_mismatched_schema_version() {
        let mut snap = StateSnapshot::new(2);
        snap.insert("route", "/settings");
        snap.insert("draft", "hello \"world\"\nline 2");
        let json = snap.to_json().unwrap();
        let restored = StateSnapshot::from_json_checked(&json, 2).unwrap();
        assert_eq!(restored.get("route"), Some("/settings"));
        assert_eq!(restored.get("draft"), Some("hello \"world\"\nline 2"));
        assert!(StateSnapshot::from_json_checked(&json, 3).is_none());
    }
}
