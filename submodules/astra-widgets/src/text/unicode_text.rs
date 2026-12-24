//! Script-class word segmentation and grapheme-cluster helpers for CJK/Japanese,
//! Arabic/Hebrew diacritics, variation selectors, and emoji ZWJ sequences.

/// Script category used to break words sensibly in spaceless scripts (Japanese, CJK)
/// and mixed bidirectional text (Arabic, Hebrew, Latin).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScriptClass {
    Space,
    Latin,
    Hiragana,
    Katakana,
    Cjk,
    Arabic,
    Hebrew,
    Other,
}

pub(crate) fn script_class(ch: char) -> ScriptClass {
    if ch.is_whitespace() {
        return ScriptClass::Space;
    }
    match ch as u32 {
        0x3040..=0x309F => ScriptClass::Hiragana,
        0x30A0..=0x30FF | 0x31F0..=0x31FF => ScriptClass::Katakana,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3000..=0x303F => ScriptClass::Cjk,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => {
            ScriptClass::Arabic
        }
        0x0590..=0x05FF | 0xFB1D..=0xFB4F => ScriptClass::Hebrew,
        _ if ch.is_alphanumeric() || ch == '_' => ScriptClass::Latin,
        _ => ScriptClass::Other,
    }
}

/// Returns `true` for combining diacritics, Arabic tashkeel, Hebrew niqqud,
/// Japanese NFD dakuten/handakuten, variation selectors, and emoji skin-tone modifiers.
pub(crate) fn is_combining_or_extender(ch: char) -> bool {
    matches!(
        ch as u32,
        0x0300..=0x036F   // Combining Diacritical Marks
        | 0x0591..=0x05C7 // Hebrew niqqud / cantillation
        | 0x0610..=0x061A // Arabic signs
        | 0x064B..=0x065F // Arabic tashkeel (harakat)
        | 0x0670          // Arabic superscript alef
        | 0x06D6..=0x06ED // Arabic annotation marks
        | 0x3099..=0x309A // Japanese combining dakuten / handakuten (NFD)
        | 0xFE00..=0xFE0F // Variation Selectors
        | 0x20DD..=0x20E0 // Combining Enclosing marks
        | 0x20E3          // Combining Enclosing Keycap (e.g. 1️⃣)
        | 0x1F3FB..=0x1F3FF // Emoji skin-tone modifiers
    )
}

/// Returns `true` for Regional Indicator symbols (`U+1F1E6..=U+1F1FF`) used in flag emoji pairs.
pub(crate) fn is_regional_indicator(ch: char) -> bool {
    matches!(ch as u32, 0x1F1E6..=0x1F1FF)
}

/// Steps back across the second symbol of a Regional Indicator flag pair when `text[..pos]`
/// ends with an even number of consecutive Regional Indicators.
pub(crate) fn adjust_prev_regional_indicator(text: &str, pos: usize) -> usize {
    let mut ri_count = 0usize;
    let mut scan = pos;
    while let Some((idx, ch)) = text[..scan].char_indices().next_back() {
        if is_regional_indicator(ch) {
            ri_count += 1;
            scan = idx;
        } else {
            break;
        }
    }
    if ri_count >= 2 && ri_count.is_multiple_of(2) {
        text[..pos]
            .char_indices()
            .rev()
            .nth(1)
            .map_or(0, |(idx, _)| idx)
    } else {
        pos
    }
}

/// Advances past the second symbol of a Regional Indicator flag pair starting at `pos`.
pub(crate) fn adjust_next_regional_indicator(text: &str, pos: usize, after_first: usize) -> usize {
    let Some(first) = text[pos..].chars().next() else {
        return after_first;
    };
    if !is_regional_indicator(first) {
        return after_first;
    }
    let Some(second) = text[after_first..].chars().next() else {
        return after_first;
    };
    if is_regional_indicator(second) {
        // Only pair if an even number of RIs precede `pos` (per UAX #29 GB12/GB13).
        let mut preceding = 0usize;
        let mut scan = pos;
        while let Some((idx, ch)) = text[..scan].char_indices().next_back() {
            if is_regional_indicator(ch) {
                preceding += 1;
                scan = idx;
            } else {
                break;
            }
        }
        if preceding.is_multiple_of(2) {
            return after_first + second.len_utf8();
        }
    }
    after_first
}

/// Steps backward one grapheme cluster (CRLF, Regional Indicator pairs, combining marks, ZWJ).
pub(crate) fn prev_grapheme_boundary(text: &str, pos: usize) -> usize {
    let mut p = pos.min(text.len());
    if p == 0 {
        return 0;
    }
    let ri = adjust_prev_regional_indicator(text, p);
    if ri != p {
        return ri;
    }
    loop {
        let Some((idx, ch)) = text[..p].char_indices().next_back() else {
            return 0;
        };
        p = idx;
        if ch == '\n' && p > 0 && text.as_bytes()[p - 1] == b'\r' {
            p -= 1;
            break;
        }
        if is_combining_or_extender(ch) && p > 0 {
            continue;
        }
        if p > 0 && text[..p].ends_with('\u{200D}') {
            p -= '\u{200D}'.len_utf8();
            continue;
        }
        break;
    }
    p
}

/// Steps forward one grapheme cluster (CRLF, Regional Indicator pairs, combining marks, ZWJ).
pub(crate) fn next_grapheme_boundary(text: &str, pos: usize) -> usize {
    let len = text.len();
    let mut p = pos.min(len);
    if p >= len {
        return len;
    }
    let Some(first) = text[p..].chars().next() else {
        return len;
    };
    let ri_end = adjust_next_regional_indicator(text, p, p + first.len_utf8());
    if ri_end != p + first.len_utf8() {
        return ri_end;
    }
    p += first.len_utf8();
    if first == '\r' && p < len && text.as_bytes()[p] == b'\n' {
        return p + 1;
    }
    while p < len {
        let next = text[p..].chars().next().unwrap();
        if is_combining_or_extender(next) {
            p += next.len_utf8();
        } else if next == '\u{200D}' {
            p += next.len_utf8();
            if let Some(joined) = text[p..].chars().next() {
                p += joined.len_utf8();
            }
        } else {
            break;
        }
    }
    p
}
