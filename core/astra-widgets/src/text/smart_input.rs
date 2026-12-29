//! Smart typography and IDE/editor auto-pair closing helpers.

/// Returns the matching closing delimiter when `ch` opens a pair (`()`, `[]`, `{}`, `""`, `''`, `` `` ``).
#[must_use]
pub const fn closing_pair_for(ch: char) -> Option<char> {
    match ch {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '\'' => Some('\''),
        '`' => Some('`'),
        _ => None,
    }
}

/// Returns `true` when typing `ch` should skip over an identical already-present closing char.
#[must_use]
pub const fn should_overtype(typed: char, next_char: Option<char>) -> bool {
    matches!(typed, ')' | ']' | '}' | '"' | '\'' | '`') && matches!(next_char, Some(n) if n == typed)
}

/// Converts straight quotes into typographic curly quotes based on the preceding character.
#[must_use]
pub fn smart_quote(ch: char, prev_char: Option<char>) -> char {
    let at_open = prev_char.is_none_or(|p| p.is_whitespace() || matches!(p, '(' | '[' | '{' | '—'));
    match ch {
        '"' => {
            if at_open {
                '“'
            } else {
                '”'
            }
        }
        '\'' => {
            if at_open {
                '‘'
            } else {
                '’'
            }
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_pair_overtype_and_smart_quotes() {
        assert_eq!(closing_pair_for('('), Some(')'));
        assert_eq!(closing_pair_for('a'), None);
        assert!(should_overtype(')', Some(')')));
        assert!(!should_overtype('(', Some(')')));
        assert_eq!(smart_quote('"', None), '“');
        assert_eq!(smart_quote('"', Some('x')), '”');
        assert_eq!(smart_quote('\'', Some(' ')), '‘');
        assert_eq!(smart_quote('\'', Some('n')), '’');
    }
}
