//! Multi-line text wrapping, ellipsis truncation, font style, and alignment resolution.

use astra_render::{TextAlign, TextWeightStyle};
use astra_text::{FontStyle, TextEngine};
use astra_widgets::{FontWeightMode, TextAlignMode};

const FALLBACK_CHAR_WIDTH_RATIO: f32 = 0.56;
const ELLIPSIS: &str = "…";

/// Options controlling [`wrap_text_lines`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WrapOptions {
    pub max_width: f32,
    pub font_size: f32,
    pub style: FontStyle,
    pub max_lines: Option<usize>,
    pub ellipsis: bool,
}

/// Resolves a `(FontStyle, TextWeightStyle)` pair from optional `font_family` and `font_weight`.
#[must_use]
pub fn resolve_font_style(
    family: Option<&str>,
    weight: Option<FontWeightMode>,
) -> (FontStyle, TextWeightStyle) {
    let fam = family.map(|f| f.trim().to_ascii_lowercase());
    let is_mono = matches!(fam.as_deref(), Some("mono" | "monospace"));
    if matches!(fam.as_deref(), Some("display")) {
        return (FontStyle::Display, TextWeightStyle::Display);
    }

    if is_mono {
        match weight {
            Some(FontWeightMode::Bold) => (FontStyle::MonoBold, TextWeightStyle::MonoBold),
            Some(FontWeightMode::Italic) => (FontStyle::MonoItalic, TextWeightStyle::MonoItalic),
            _ => (FontStyle::Mono, TextWeightStyle::Mono),
        }
    } else {
        match weight {
            Some(FontWeightMode::Bold) => (FontStyle::SansBold, TextWeightStyle::SansBold),
            Some(FontWeightMode::SemiBold) => {
                (FontStyle::SansSemiBold, TextWeightStyle::SansSemiBold)
            }
            Some(FontWeightMode::Medium) => (FontStyle::SansMedium, TextWeightStyle::SansMedium),
            _ => (FontStyle::Sans, TextWeightStyle::Sans),
        }
    }
}

/// Resolves a [`TextAlign`] from an optional modifier enum, falling back to `fallback` when unset.
#[must_use]
pub fn resolve_text_align(align: Option<TextAlignMode>, fallback: TextAlign) -> TextAlign {
    resolve_text_align_for_dir(align, fallback, false)
}

/// Resolves a [`TextAlign`] honoring logical `Start`/`End` against `is_rtl`
/// while keeping explicit `Left`/`Right` physical.
#[must_use]
pub fn resolve_text_align_for_dir(
    align: Option<TextAlignMode>,
    fallback: TextAlign,
    is_rtl: bool,
) -> TextAlign {
    match align {
        Some(TextAlignMode::Left) => TextAlign::Start,
        Some(TextAlignMode::Right) => TextAlign::End,
        Some(TextAlignMode::Start) if is_rtl => TextAlign::End,
        Some(TextAlignMode::Start) => TextAlign::Start,
        Some(TextAlignMode::End) if is_rtl => TextAlign::Start,
        Some(TextAlignMode::End) => TextAlign::End,
        Some(TextAlignMode::Center) => TextAlign::Center,
        None => fallback,
    }
}

/// Wraps `text` into display lines honoring explicit `\n` breaks, `opts.max_width`,
/// `opts.max_lines`, and `opts.ellipsis`.
///
/// Uses `engine.measure_width` when `engine` has loaded fonts, otherwise falls back to
/// `chars * font_size * 0.56`.
#[must_use]
pub fn wrap_text_lines(
    text: &str,
    opts: WrapOptions,
    engine: Option<&mut TextEngine>,
) -> Vec<String> {
    wrap_text_lines_with_spacing(text, opts, 0.0, engine)
}

/// Same as [`wrap_text_lines`] while accounting for per-character `letter_spacing` (logical px).
#[must_use]
pub fn wrap_text_lines_with_spacing(
    text: &str,
    opts: WrapOptions,
    letter_spacing: f32,
    mut engine: Option<&mut TextEngine>,
) -> Vec<String> {
    if opts.max_lines == Some(0) {
        return Vec::new();
    }

    let bounded = opts.max_width.is_finite() && opts.max_width > 0.0;
    let mut lines = Vec::new();

    for raw_para in text.split('\n') {
        let para = raw_para.strip_suffix('\r').unwrap_or(raw_para);
        if !bounded {
            lines.push(para.to_owned());
        } else {
            wrap_paragraph(para, opts, letter_spacing, &mut engine, &mut lines);
        }
    }

    if let Some(limit) = opts.max_lines {
        if lines.len() > limit {
            lines.truncate(limit);
            if opts.ellipsis {
                if let Some(last) = lines.last_mut() {
                    fit_with_ellipsis(last, opts, letter_spacing, &mut engine);
                }
            }
        }
    }

    lines
}

fn measure_width(
    text: &str,
    opts: WrapOptions,
    letter_spacing: f32,
    engine: &mut Option<&mut TextEngine>,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let base = match engine.as_deref_mut() {
        Some(te) if te.has_fonts() => te.measure_width(text, opts.style, opts.font_size),
        _ => text.chars().count() as f32 * opts.font_size * FALLBACK_CHAR_WIDTH_RATIO,
    };
    let delta = if letter_spacing.is_finite() && letter_spacing.abs() > 1e-5 {
        text.chars().count().saturating_sub(1) as f32 * letter_spacing
    } else {
        0.0
    };
    (base + delta).max(0.0)
}

fn wrap_paragraph(
    para: &str,
    opts: WrapOptions,
    letter_spacing: f32,
    engine: &mut Option<&mut TextEngine>,
    out: &mut Vec<String>,
) {
    let mut words = para.split_whitespace();
    let Some(first) = words.next() else {
        out.push(String::new());
        return;
    };

    let mut current = String::new();
    push_word(first, opts, letter_spacing, engine, &mut current, out);

    for word in words {
        let prev_len = current.len();
        current.push(' ');
        current.push_str(word);
        if measure_width(&current, opts, letter_spacing, engine) > opts.max_width {
            current.truncate(prev_len);
            out.push(std::mem::take(&mut current));
            push_word(word, opts, letter_spacing, engine, &mut current, out);
        }
    }

    out.push(current);
}

fn push_word(
    word: &str,
    opts: WrapOptions,
    letter_spacing: f32,
    engine: &mut Option<&mut TextEngine>,
    current: &mut String,
    out: &mut Vec<String>,
) {
    if measure_width(word, opts, letter_spacing, engine) <= opts.max_width {
        current.push_str(word);
        return;
    }
    for ch in word.chars() {
        let prev_len = current.len();
        current.push(ch);
        if prev_len > 0 && measure_width(current, opts, letter_spacing, engine) > opts.max_width {
            current.truncate(prev_len);
            out.push(std::mem::take(current));
            current.push(ch);
        }
    }
}

fn fit_with_ellipsis(
    line: &mut String,
    opts: WrapOptions,
    letter_spacing: f32,
    engine: &mut Option<&mut TextEngine>,
) {
    let bounded = opts.max_width.is_finite() && opts.max_width > 0.0;
    let trimmed_len = line.trim_end().len();
    line.truncate(trimmed_len);

    if !bounded {
        line.push_str(ELLIPSIS);
        return;
    }

    loop {
        let base_len = line.trim_end().len();
        line.truncate(base_len);
        line.push_str(ELLIPSIS);
        if measure_width(line, opts, letter_spacing, engine) <= opts.max_width || base_len == 0 {
            return;
        }
        line.truncate(base_len);
        line.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(max_width: f32, max_lines: Option<usize>, ellipsis: bool) -> WrapOptions {
        WrapOptions {
            max_width,
            font_size: 10.0,
            style: FontStyle::Sans,
            max_lines,
            ellipsis,
        }
    }

    #[test]
    fn resolves_font_styles_and_alignments() {
        assert_eq!(
            resolve_font_style(Some("mono"), Some(FontWeightMode::Bold)),
            (FontStyle::MonoBold, TextWeightStyle::MonoBold)
        );
        assert_eq!(
            resolve_font_style(Some("mono"), None),
            (FontStyle::Mono, TextWeightStyle::Mono)
        );
        assert_eq!(
            resolve_font_style(Some("sans"), Some(FontWeightMode::Bold)),
            (FontStyle::SansBold, TextWeightStyle::SansBold)
        );
        assert_eq!(
            resolve_font_style(None, Some(FontWeightMode::SemiBold)),
            (FontStyle::SansSemiBold, TextWeightStyle::SansSemiBold)
        );
        assert_eq!(
            resolve_font_style(None, None),
            (FontStyle::Sans, TextWeightStyle::Sans)
        );
        assert_eq!(
            resolve_text_align(Some(TextAlignMode::Left), TextAlign::End),
            TextAlign::Start
        );
        assert_eq!(
            resolve_text_align(Some(TextAlignMode::Center), TextAlign::Start),
            TextAlign::Center
        );
        assert_eq!(
            resolve_text_align(Some(TextAlignMode::Right), TextAlign::Start),
            TextAlign::End
        );
        assert_eq!(
            resolve_text_align(None, TextAlign::Center),
            TextAlign::Center
        );
    }

    #[test]
    fn wraps_preserves_newlines_and_ellipsizes() {
        // Fallback char width at font_size 10.0 is 5.6 px; 10 chars = 56.0 px.
        let lines = wrap_text_lines("alpha beta\n\ngamma delta", opts(56.0, None, false), None);
        assert_eq!(lines, vec!["alpha beta", "", "gamma", "delta"]);

        let truncated = wrap_text_lines("alpha beta gamma delta", opts(56.0, Some(2), true), None);
        assert_eq!(truncated.len(), 2);
        assert!(truncated[1].ends_with('…'));
        assert!(truncated[1].chars().count() as f32 * 5.6 <= 56.0 + 1e-3);
    }
}
