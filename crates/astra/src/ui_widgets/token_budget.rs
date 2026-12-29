//! Ultra-terse single-line UI spec parser for token-efficient AI-assisted UI generation.
//!
//! Example specs:
//! - `"kpi:Revenue|$42.8K|+12%"`
//! - `"btn:Save:save_id"`
//! - `"kv:Latency|4.2 ms"`
//! - `"txt:Welcome back"`

/// Parsed compact UI instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompactSpec {
    Text(String),
    Button { label: String, action_id: String },
    KeyValue { key: String, value: String },
    Kpi { label: String, value: String, delta: String },
}

/// Parses a single terse `kind:arg1|arg2|...` line into a [`CompactSpec`].
#[must_use]
pub fn parse_compact_spec(line: &str) -> Option<CompactSpec> {
    let trimmed = line.trim();
    let (kind, rest) = trimmed.split_once(':')?;
    let mut parts = rest.split('|').map(str::trim);
    match kind.trim() {
        "txt" => Some(CompactSpec::Text(rest.trim().to_owned())),
        "btn" => {
            let first = parts.next()?;
            let (label, action_id) = match parts.next() {
                Some(id) => (first.to_owned(), id.to_owned()),
                None => match first.split_once(':') {
                    Some((l, id)) => (l.trim().to_owned(), id.trim().to_owned()),
                    None => (first.to_owned(), first.to_owned()),
                },
            };
            Some(CompactSpec::Button { label, action_id })
        }
        "kv" => Some(CompactSpec::KeyValue {
            key: parts.next()?.to_owned(),
            value: parts.next()?.to_owned(),
        }),
        "kpi" => Some(CompactSpec::Kpi {
            label: parts.next()?.to_owned(),
            value: parts.next()?.to_owned(),
            delta: parts.next().unwrap_or("").to_owned(),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_terse_ai_friendly_ui_lines() {
        assert_eq!(
            parse_compact_spec("kpi:Revenue|$42.8K|+12%"),
            Some(CompactSpec::Kpi {
                label: "Revenue".into(),
                value: "$42.8K".into(),
                delta: "+12%".into(),
            })
        );
        assert_eq!(
            parse_compact_spec("btn:Save:save_id"),
            Some(CompactSpec::Button {
                label: "Save".into(),
                action_id: "save_id".into(),
            })
        );
        assert_eq!(parse_compact_spec("unknown:foo"), None);
    }
}
