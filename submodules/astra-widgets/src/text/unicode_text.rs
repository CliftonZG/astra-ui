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
