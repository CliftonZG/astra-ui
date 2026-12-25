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
        let line_height = font_size_px * opts.line_height_multiplier;
        let max_w = opts.max_width.max(0.0);
        let mut lines: Vec<LayoutLine> = Vec::new();
        let mut truncated = false;

        for raw in text.split('\n') {
            if raw.is_empty() {
                lines.push(LayoutLine {
                    text: String::new(),
                    width: 0.0,
                });
                continue;
            }
            match opts.wrap {
                TextWrap::None => {
                    let w = self.measure_width(raw, style, font_size_px);
                    if max_w.is_finite() && w > max_w && opts.overflow == TextOverflow::Ellipsis {
                        let (clipped, cw) =
                            self.truncate_with_ellipsis(raw, style, font_size_px, max_w);
                        lines.push(LayoutLine {
                            text: clipped,
                            width: cw,
                        });
                        truncated = true;
                    } else {
                        lines.push(LayoutLine {
                            text: raw.to_string(),
                            width: w,
                        });
                    }
                }
                TextWrap::Character => {
                    self.push_char_wrapped(raw, style, font_size_px, max_w, &mut lines);
                }
                TextWrap::Word => {
                    self.push_word_wrapped(raw, style, font_size_px, max_w, &mut lines);
                }
            }
        }

        if let Some(limit) = opts.max_lines {
            let cap = limit.max(1);
            if lines.len() > cap {
                lines.truncate(cap);
                truncated = true;
                if opts.overflow == TextOverflow::Ellipsis {
                    if let Some(last) = lines.last_mut() {
                        let (clipped, cw) =
                            self.truncate_with_ellipsis(&last.text, style, font_size_px, max_w);
                        last.text = clipped;
                        last.width = cw;
                    }
                }
            }
        }

        if lines.is_empty() {
            lines.push(LayoutLine {
                text: String::new(),
                width: 0.0,
            });
        }

        let width = lines.iter().map(|l| l.width).fold(0.0_f32, f32::max);
        let height = lines.len() as f32 * line_height;
        TextLayout {
            lines,
            width,
            height,
            line_height,
            truncated,
        }
    }

    fn push_word_wrapped(
        &mut self,
        raw: &str,
        style: FontStyle,
        font_size_px: f32,
        max_w: f32,
        out: &mut Vec<LayoutLine>,
    ) {
        if !max_w.is_finite() {
            let w = self.measure_width(raw, style, font_size_px);
            out.push(LayoutLine {
                text: raw.to_string(),
                width: w,
            });
            return;
        }
        let mut current = String::new();
        let mut current_w = 0.0_f32;

        for word in raw.split_whitespace() {
            let word_w = self.measure_width(word, style, font_size_px);
            if current.is_empty() {
                if word_w <= max_w {
                    current.push_str(word);
                    current_w = word_w;
                } else {
                    let mut parts = Vec::new();
                    self.push_char_wrapped(word, style, font_size_px, max_w, &mut parts);
                    if let Some(last) = parts.pop() {
                        out.extend(parts);
                        current = last.text;
                        current_w = last.width;
                    }
                }
            } else {
                let candidate = format!("{current} {word}");
                let cand_w = self.measure_width(&candidate, style, font_size_px);
                if cand_w <= max_w {
                    current = candidate;
                    current_w = cand_w;
                } else {
                    out.push(LayoutLine {
                        text: std::mem::take(&mut current),
                        width: current_w,
                    });
                    current_w = 0.0;
                    if word_w <= max_w {
                        current.push_str(word);
                        current_w = word_w;
                    } else {
                        let mut parts = Vec::new();
                        self.push_char_wrapped(word, style, font_size_px, max_w, &mut parts);
                        if let Some(last) = parts.pop() {
                            out.extend(parts);
                            current = last.text;
                            current_w = last.width;
                        }
                    }
                }
            }
        }
        if !current.is_empty() {
            out.push(LayoutLine {
                text: current,
                width: current_w,
            });
        }
    }

    fn push_char_wrapped(
        &mut self,
        raw: &str,
        style: FontStyle,
        font_size_px: f32,
        max_w: f32,
        out: &mut Vec<LayoutLine>,
    ) {
        let mut current = String::new();
        let mut current_w = 0.0_f32;
        for ch in raw.chars() {
            let mut next = current.clone();
            next.push(ch);
            let next_w = self.measure_width(&next, style, font_size_px);
            if !current.is_empty() && max_w.is_finite() && next_w > max_w {
                out.push(LayoutLine {
                    text: std::mem::take(&mut current),
                    width: current_w,
                });
                current.push(ch);
                current_w = self.measure_width(&current, style, font_size_px);
            } else {
                current = next;
                current_w = next_w;
            }
        }
        if !current.is_empty() {
            out.push(LayoutLine {
                text: current,
                width: current_w,
            });
        }
    }

    fn truncate_with_ellipsis(
        &mut self,
        text: &str,
        style: FontStyle,
        font_size_px: f32,
        max_w: f32,
    ) -> (String, f32) {
        let ell_w = self.measure_width(ELLIPSIS, style, font_size_px);
        if ell_w >= max_w {
            return (ELLIPSIS.to_string(), ell_w);
        }
        let mut trimmed = String::new();
        let mut best_text = ELLIPSIS.to_string();
        let mut best_w = ell_w;
        for ch in text.chars() {
            trimmed.push(ch);
            let cand = format!("{trimmed}{ELLIPSIS}");
            let w = self.measure_width(&cand, style, font_size_px);
            if w <= max_w {
                best_text = cand;
                best_w = w;
            } else {
                break;
            }
        }
        (best_text, best_w)
    }
}
