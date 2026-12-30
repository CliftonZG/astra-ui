//! Shaped paragraph layout with word/character wrapping and ellipsis truncation.

use crate::shaper::{FontStyle, TextEngine};

/// Default wrapping strategy for text inside a bounded width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextWrap {
    /// Wraps at word boundaries; falls back to character breaking for unbroken tokens wider than `max_width`.
    #[default]
    Word,
    /// Breaks strictly at character boundaries.
    Character,
    /// Disables wrapping (single line per explicit `\n`).
    None,
}

/// Overflow handling when a line or paragraph exceeds `max_width` or `max_lines`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextOverflow {
    /// Truncates with `"…"` so the visible text fits strictly within `max_width`.
    #[default]
    Ellipsis,
    /// Hard-clips at the container boundary without appending an ellipsis.
    Clip,
    /// Allows text to extend past `max_width` (opt-out for purists / overlays).
    Visible,
}

/// Layout parameters passed to [`TextEngine::layout_paragraph`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParagraphOptions {
    pub max_width: f32,
    pub wrap: TextWrap,
    pub overflow: TextOverflow,
    pub max_lines: Option<usize>,
    pub line_height_multiplier: f32,
}

impl Default for ParagraphOptions {
    fn default() -> Self {
        Self {
            max_width: f32::INFINITY,
            wrap: TextWrap::Word,
            overflow: TextOverflow::Ellipsis,
            max_lines: None,
            line_height_multiplier: 1.35,
        }
    }
}

/// One laid-out visual line with its measured shaped advance width.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutLine {
    pub text: String,
    pub width: f32,
}

/// Result of laying out a paragraph inside width/line constraints.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextLayout {
    pub lines: Vec<LayoutLine>,
    pub width: f32,
    pub height: f32,
    pub line_height: f32,
    pub truncated: bool,
}

const ELLIPSIS: &str = "…";

impl TextEngine {
    /// Lays out `text` into wrapped/truncated lines using real shaped glyph advances.
    pub fn layout_paragraph(
        &mut self,
        text: &str,
        style: FontStyle,
        font_size_px: f32,
        opts: ParagraphOptions,
    ) -> TextLayout {
        layout_measured(text, font_size_px, opts, |s| {
            self.measure_width(s, style, font_size_px)
        })
    }
}

/// Lay out text using a custom advance function, e.g. to account for tracking or
/// to provide headless measurements when no font is installed.
pub fn layout_measured(
    text: &str,
    font_size: f32,
    options: ParagraphOptions,
    mut measure: impl FnMut(&str) -> f32,
) -> TextLayout {
    let width = options.max_width.max(0.);
    let cap = options.max_lines.unwrap_or(usize::MAX);
    let mut lines = Vec::new();
    let mut truncated = false;
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let natural = measure(raw);
        if natural <= width || raw.is_empty() || options.wrap == TextWrap::None {
            let mut line = LayoutLine {
                text: raw.to_owned(),
                width: natural,
            };
            if natural > width && options.overflow == TextOverflow::Ellipsis {
                ellipsize(&mut line, width, &mut measure);
                truncated = true;
            }
            lines.push(line);
        } else {
            wrap(raw, options, &mut lines, &mut measure);
        }
        if lines.len() > cap {
            lines.truncate(cap);
            truncated = true;
            if options.overflow == TextOverflow::Ellipsis {
                if let Some(last) = lines.last_mut() {
                    ellipsize(last, width, &mut measure);
                }
            }
            break;
        }
    }
    let line_height = font_size * options.line_height_multiplier;
    TextLayout {
        width: lines.iter().map(|l| l.width).fold(0., f32::max),
        height: lines.len() as f32 * line_height,
        line_height,
        lines,
        truncated,
    }
}

fn wrap(
    raw: &str,
    options: ParagraphOptions,
    lines: &mut Vec<LayoutLine>,
    measure: &mut impl FnMut(&str) -> f32,
) {
    let cap = options.max_lines.unwrap_or(usize::MAX);
    let mut current = String::new();
    let mut push = |text: &mut String, measure: &mut dyn FnMut(&str) -> f32| {
        lines.push(LayoutLine {
            width: measure(text),
            text: std::mem::take(text),
        });
        lines.len() > cap
    };
    let mut append = |word: &str, separated: bool| {
        if separated && !current.is_empty() {
            let previous = current.len();
            current.push(' ');
            current.push_str(word);
            if measure(&current) <= options.max_width {
                return false;
            }
            current.truncate(previous);
            if push(&mut current, measure) {
                return true;
            }
        }
        if measure(word) <= options.max_width {
            current.push_str(word);
            return false;
        }
        for ch in word.chars() {
            let end = current.len();
            current.push(ch);
            if end > 0 && measure(&current) > options.max_width {
                current.truncate(end);
                if push(&mut current, measure) {
                    return true;
                }
                current.push(ch);
            }
        }
        false
    };
    let full = match options.wrap {
        TextWrap::Word => raw.split_whitespace().any(|word| append(word, true)),
        TextWrap::Character => append(raw, false),
        TextWrap::None => false,
    };
    if !full {
        push(&mut current, measure);
    }
}

fn ellipsize(line: &mut LayoutLine, width: f32, measure: &mut impl FnMut(&str) -> f32) {
    if line.width <= width && line.text.ends_with(ELLIPSIS) {
        return;
    }
    if measure(ELLIPSIS) > width {
        line.text.clear();
        line.width = 0.;
        return;
    }
    let mut best = String::from(ELLIPSIS);
    let mut candidate = String::new();
    for ch in line.text.trim_end().chars() {
        candidate.push(ch);
        candidate.push_str(ELLIPSIS);
        if measure(&candidate) > width {
            break;
        }
        best.clone_from(&candidate);
        candidate.pop();
    }
    line.width = measure(&best);
    line.text = best;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncation_fits_even_when_text_already_ends_in_an_ellipsis() {
        for (width, expected) in [(4., "abc…"), (0.5, "")] {
            let options = ParagraphOptions {
                max_width: width,
                wrap: TextWrap::None,
                ..Default::default()
            };
            let result = layout_measured("abcdef…", 10., options, |s| s.chars().count() as f32);
            assert!(result.truncated);
            assert_eq!(result.lines[0].text, expected);
            assert!(result.width <= width);
        }
    }
}
