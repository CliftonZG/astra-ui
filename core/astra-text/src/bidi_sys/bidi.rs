//! Lightweight Unicode BiDi run detection and visual reordering (UAX #9 inspired).

/// Paragraph or run writing direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextDirection {
    #[default]
    Ltr,
    Rtl,
    /// Infer direction from the first strongly directional character in the text.
    Auto,
}

impl TextDirection {
    /// Returns `true` when explicitly right-to-left.
    #[must_use]
    pub const fn is_rtl(self) -> bool {
        matches!(self, Self::Rtl)
    }
}

/// Contiguous slice of text sharing a single resolved embedding level and direction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BidiRun {
    pub text: String,
    pub direction: TextDirection,
    pub level: u8,
}

/// Returns `true` if `ch` belongs to a right-to-left script (Hebrew, Arabic, Syriac, Thaana, etc.).
#[must_use]
pub fn is_rtl_char(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x0590..=0x05FF // Hebrew
        | 0x0600..=0x06FF // Arabic
        | 0x0700..=0x074F // Syriac
        | 0x0750..=0x077F // Arabic Supplement
        | 0x0780..=0x07BF // Thaana
        | 0x08A0..=0x08FF // Arabic Extended-A
        | 0xFB1D..=0xFB4F // Hebrew Presentation Forms
        | 0xFB50..=0xFDFF // Arabic Presentation Forms-A
        | 0xFE70..=0xFEFF // Arabic Presentation Forms-B
    )
}

/// Returns `true` if `text` contains at least one right-to-left character.
#[must_use]
pub fn has_rtl(text: &str) -> bool {
    text.chars().any(is_rtl_char)
}

/// Resolves the paragraph base direction using the first strong character (UAX #9 P2/P3).
#[must_use]
pub fn resolve_base_direction(text: &str) -> TextDirection {
    for ch in text.chars() {
        if is_rtl_char(ch) {
            return TextDirection::Rtl;
        }
        if ch.is_alphabetic() {
            return TextDirection::Ltr;
        }
    }
    TextDirection::Ltr
}

/// Splits `text` into contiguous directional runs using `base` (`Auto` resolves from content).
#[must_use]
pub fn split_bidi_runs(text: &str, base: TextDirection) -> Vec<BidiRun> {
    if text.is_empty() {
        return Vec::new();
    }
    let resolved_base = match base {
        TextDirection::Auto => resolve_base_direction(text),
        explicit => explicit,
    };
    let base_level = if resolved_base.is_rtl() { 1 } else { 0 };
    let mut runs: Vec<BidiRun> = Vec::new();

    for ch in text.chars() {
        let (dir, level) = if is_rtl_char(ch) {
            (TextDirection::Rtl, 1)
        } else if ch.is_ascii_digit() || ch.is_alphabetic() {
            (TextDirection::Ltr, if base_level == 1 { 2 } else { 0 })
        } else {
            (resolved_base, base_level)
        };
        if let Some(last) = runs.last_mut() {
            if last.direction == dir && last.level == level {
                last.text.push(ch);
                continue;
            }
        }
        let mut s = String::new();
        s.push(ch);
        runs.push(BidiRun {
            text: s,
            direction: dir,
            level,
        });
    }
    runs
}

/// Reorders logical [`BidiRun`]s into visual left-to-right display order (UAX #9 L2 rule).
#[must_use]
pub fn reorder_visual_runs(runs: &[BidiRun]) -> Vec<BidiRun> {
    if runs.len() <= 1 {
        return runs.to_vec();
    }
    let mut out = runs.to_vec();
    let max_level = out.iter().map(|r| r.level).max().unwrap_or(0);
    let min_odd = out
        .iter()
        .map(|r| r.level)
        .filter(|l| l % 2 == 1)
        .min()
        .unwrap_or(max_level + 1);
    if min_odd > max_level {
        return out;
    }

    for level in (min_odd..=max_level).rev() {
        let mut i = 0;
        while i < out.len() {
            if out[i].level >= level {
                let start = i;
                while i < out.len() && out[i].level >= level {
                    i += 1;
                }
                out[start..i].reverse();
            } else {
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_base_direction_for_ltr_and_rtl_scripts() {
        assert_eq!(resolve_base_direction("Hello مرحبا"), TextDirection::Ltr);
        assert_eq!(resolve_base_direction("مرحبا Hello"), TextDirection::Rtl);
        assert_eq!(resolve_base_direction("12345"), TextDirection::Ltr);
        assert!(has_rtl("שלום"));
        assert!(!has_rtl("Astra UI"));
    }

    #[test]
    fn splits_and_reorders_mixed_bidi_runs_visually() {
        let runs = split_bidi_runs("Hello مرحبا", TextDirection::Auto);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].direction, TextDirection::Ltr);
        assert_eq!(runs[1].direction, TextDirection::Rtl);

        let visual = reorder_visual_runs(&runs);
        assert_eq!(visual.len(), 2);
        assert_eq!(visual[0].text, "Hello ");
        assert_eq!(visual[1].text, "مرحبا");

        let rtl_runs = split_bidi_runs("مرحبا Hello", TextDirection::Auto);
        let rtl_visual = reorder_visual_runs(&rtl_runs);
        assert_eq!(rtl_visual.first().unwrap().text, "Hello");
        assert_eq!(rtl_visual.last().unwrap().text, "مرحبا ");
    }
}
