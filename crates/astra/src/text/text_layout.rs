//! Multi-line text wrapping, ellipsis truncation, font style, and alignment resolution.

use astra_render::{TextAlign, TextWeightStyle};
use astra_text::{FontStyle, ParagraphOptions, TextEngine, TextLayout, TextOverflow, TextWrap};
use astra_widgets::{FontWeightMode, TextAlignMode, ViewModifier};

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
    engine: Option<&mut TextEngine>,
) -> Vec<String> {
    let options = ParagraphOptions {
        max_width: opts.max_width,
        max_lines: opts.max_lines,
        overflow: if opts.ellipsis {
            TextOverflow::Ellipsis
        } else {
            TextOverflow::Clip
        },
        ..Default::default()
    };
    layout_with_spacing(
        text,
        opts.style,
        opts.font_size,
        options,
        letter_spacing,
        engine,
    )
    .lines
    .into_iter()
    .map(|line| line.text)
    .collect()
}

/// Intrinsic sizing, final width measurement and painting share these label defaults.
/// Only painting supplies a height limit; layout needs to know the requested height.
pub(crate) fn layout_label(
    label: &str,
    modifiers: &ViewModifier,
    style: FontStyle,
    font_size: f32,
    width: f32,
    height: Option<f32>,
    engine: Option<&mut TextEngine>,
) -> TextLayout {
    let line_height = crate::measure::resolve_line_height(font_size, modifiers.line_height);
    let mut max_lines = modifiers.max_lines;
    if let Some(height) = height {
        let visible = (height / line_height + 0.001).floor().max(1.) as usize;
        max_lines = Some(visible.min(max_lines.unwrap_or(usize::MAX)));
    }
    let wrap = modifiers.wrap != Some(false);
    let ellipsis = wrap || modifiers.ellipsis || modifiers.max_lines.is_some();
    let options = ParagraphOptions {
        wrap: if wrap { TextWrap::Word } else { TextWrap::None },
        overflow: if ellipsis {
            TextOverflow::Ellipsis
        } else {
            TextOverflow::Visible
        },
        max_width: width.max(1.),
        max_lines,
        line_height_multiplier: line_height / font_size,
    };
    layout_with_spacing(
        label,
        style,
        font_size,
        options,
        modifiers.letter_spacing.unwrap_or_default(),
        engine,
    )
}

fn layout_with_spacing(
    label: &str,
    style: FontStyle,
    font_size: f32,
    options: ParagraphOptions,
    spacing: f32,
    mut engine: Option<&mut TextEngine>,
) -> TextLayout {
    astra_text::paragraph::layout_measured(label, font_size, options, |run| {
        let width =
            crate::measure::measure_label_width(run, style, font_size, engine.as_deref_mut());
        (width + crate::measure::letter_spacing_delta(run, Some(spacing))).max(0.)
    })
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
