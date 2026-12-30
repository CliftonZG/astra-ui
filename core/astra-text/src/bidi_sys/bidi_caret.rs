//! Visual caret positioning, hit-testing, and selection run mapping for mixed BiDi text.
//!
//! Builds on [`crate::bidi::split_bidi_runs`], [`crate::bidi::reorder_visual_runs`], and
//! [`crate::TextEngine::measure_width`] to map between logical UTF-8 byte offsets and
//! left-to-right visual X coordinates across mixed LTR/RTL lines.

use crate::bidi::{reorder_visual_runs, split_bidi_runs, BidiRun, TextDirection};
use crate::shaper::{FontStyle, TextEngine};

/// A single directional run placed in visual left-to-right display order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisualRunSpan {
    /// Inclusive UTF-8 byte offset in the logical source string.
    pub logical_start: usize,
    /// Exclusive UTF-8 byte offset in the logical source string.
    pub logical_end: usize,
    /// Visual left edge in logical pixels from the line origin (`0.0`).
    pub x_start: f32,
    /// Measured advance width of this run in logical pixels.
    pub width: f32,
    /// Resolved writing direction for this run (`Ltr` or `Rtl`).
    pub direction: TextDirection,
}

/// Splits `text` into directional runs, reorders them visually left-to-right, and
/// measures each run's visual horizontal span using [`TextEngine::measure_width`].
#[must_use]
pub fn layout_visual_runs(
    text: &str,
    base: TextDirection,
    style: FontStyle,
    font_size: f32,
    engine: &mut TextEngine,
) -> Vec<VisualRunSpan> {
    if text.is_empty() {
        return Vec::new();
    }

    let logical_runs = split_bidi_runs(text, base);
    let mut logical_ranges = Vec::with_capacity(logical_runs.len());
    let mut byte_offset = 0;
    for run in &logical_runs {
        let end = byte_offset + run.text.len();
        logical_ranges.push((byte_offset, end, run.direction));
        byte_offset = end;
    }

    // Tag each run with its logical index so duplicate run slices (e.g. multiple
    // spaces) retain their exact byte range after UAX #9 L2 visual reordering.
    let indexed_runs: Vec<BidiRun> = logical_runs
        .iter()
        .enumerate()
        .map(|(idx, run)| BidiRun {
            text: idx.to_string(),
            direction: run.direction,
            level: run.level,
        })
        .collect();
    let visual_order = reorder_visual_runs(&indexed_runs);

    let mut spans = Vec::with_capacity(visual_order.len());
    let mut cursor_x = 0.0_f32;
    for ordered in visual_order {
        let Ok(idx) = ordered.text.parse::<usize>() else {
            continue;
        };
        let (logical_start, logical_end, direction) = logical_ranges[idx];
        let slice = &text[logical_start..logical_end];
        let width = engine.measure_width(slice, style, font_size);
        spans.push(VisualRunSpan {
            logical_start,
            logical_end,
            x_start: cursor_x,
            width,
            direction,
        });
        cursor_x += width;
    }

    spans
}

/// Computes the visual X coordinate (in logical pixels) of a caret at logical UTF-8
/// byte index `byte_idx` within `text`.
///
/// Out-of-bounds or mid-character indices are clamped down to the nearest valid UTF-8
/// character boundary.
#[must_use]
pub fn visual_caret_x(
    text: &str,
    byte_idx: usize,
    base: TextDirection,
    style: FontStyle,
    font_size: f32,
    engine: &mut TextEngine,
) -> f32 {
    if text.is_empty() {
        return 0.0;
    }

    let clamped = clamp_char_boundary(text, byte_idx);
    let spans = layout_visual_runs(text, base, style, font_size, engine);
    if spans.is_empty() {
        return 0.0;
    }

    let target_span = if clamped < text.len() {
        spans
            .iter()
            .find(|s| clamped >= s.logical_start && clamped < s.logical_end)
    } else {
        spans.iter().find(|s| s.logical_end == text.len())
    };

    let Some(span) = target_span else {
        return 0.0;
    };

    let prefix_w = engine
        .measure_width(&text[span.logical_start..clamped], style, font_size)
        .min(span.width);

    if span.direction.is_rtl() {
        span.x_start + (span.width - prefix_w)
    } else {
        span.x_start + prefix_w
    }
}

/// Maps a visual X coordinate (in logical pixels) to the nearest logical UTF-8 byte
/// boundary in `text`.
#[must_use]
pub fn logical_index_at_visual_x(
    text: &str,
    visual_x: f32,
    base: TextDirection,
    style: FontStyle,
    font_size: f32,
    engine: &mut TextEngine,
) -> usize {
    if text.is_empty() {
        return 0;
    }

    let spans = layout_visual_runs(text, base, style, font_size, engine);
    let Some(first) = spans.first() else {
        return 0;
    };
    let Some(last) = spans.last() else {
        return 0;
    };

    if visual_x <= first.x_start {
        return if first.direction.is_rtl() {
            first.logical_end
        } else {
            first.logical_start
        };
    }

    if visual_x >= last.x_start + last.width {
        return if last.direction.is_rtl() {
            last.logical_start
        } else {
            last.logical_end
        };
    }

    let span = spans
        .iter()
        .find(|s| visual_x >= s.x_start && visual_x <= s.x_start + s.width)
        .unwrap_or(last);

    let target_prefix_w = if span.direction.is_rtl() {
        (span.x_start + span.width - visual_x).clamp(0.0, span.width)
    } else {
        (visual_x - span.x_start).clamp(0.0, span.width)
    };

    let run_text = &text[span.logical_start..span.logical_end];
    let mut prev_w = 0.0_f32;
    let mut prev_rel = 0_usize;

    for (char_pos, ch) in run_text.char_indices() {
        let next_rel = char_pos + ch.len_utf8();
        let next_w = engine
            .measure_width(&run_text[..next_rel], style, font_size)
            .min(span.width);
        if target_prefix_w <= next_w {
            let dist_prev = (target_prefix_w - prev_w).abs();
            let dist_next = (next_w - target_prefix_w).abs();
            return if dist_prev <= dist_next {
                span.logical_start + prev_rel
            } else {
                span.logical_start + next_rel
            };
        }
        prev_w = next_w;
        prev_rel = next_rel;
    }

    span.logical_end
}

/// Computes visual `(x_start, width)` selection highlight segments in left-to-right
/// order for the logical UTF-8 byte range `start..end` (or `end..start` if inverted).
///
/// Adjacent touching segments are merged into a single span; logical selections that
/// cross mixed LTR/RTL boundaries return multiple disjoint visual rectangles.
#[must_use]
pub fn visual_selection_spans(
    text: &str,
    start: usize,
    end: usize,
    base: TextDirection,
    style: FontStyle,
    font_size: f32,
    engine: &mut TextEngine,
) -> Vec<(f32, f32)> {
    if text.is_empty() {
        return Vec::new();
    }

    let a = clamp_char_boundary(text, start);
    let b = clamp_char_boundary(text, end);
    let (sel_start, sel_end) = if a <= b { (a, b) } else { (b, a) };
    if sel_start == sel_end {
        return Vec::new();
    }

    let spans = layout_visual_runs(text, base, style, font_size, engine);
    let mut segments: Vec<(f32, f32)> = Vec::new();

    for span in spans {
        let overlap_start = sel_start.max(span.logical_start);
        let overlap_end = sel_end.min(span.logical_end);
        if overlap_start >= overlap_end {
            continue;
        }

        let w_start = engine
            .measure_width(&text[span.logical_start..overlap_start], style, font_size)
            .min(span.width);
        let w_end = engine
            .measure_width(&text[span.logical_start..overlap_end], style, font_size)
            .min(span.width);

        let (x_left, x_right) = if span.direction.is_rtl() {
            (
                span.x_start + (span.width - w_end),
                span.x_start + (span.width - w_start),
            )
        } else {
            (span.x_start + w_start, span.x_start + w_end)
        };

        let seg_w = (x_right - x_left).max(0.0);
        if seg_w <= 0.0 {
            continue;
        }

        if let Some(prev) = segments.last_mut() {
            if (prev.0 + prev.1 - x_left).abs() <= 1e-3 {
                prev.1 = (x_right - prev.0).max(0.0);
                continue;
            }
        }
        segments.push((x_left, seg_w));
    }

    segments
}

/// Clamps `idx` to `0..=text.len()` and backs up to a valid UTF-8 character boundary.
fn clamp_char_boundary(text: &str, idx: usize) -> usize {
    let mut i = idx.min(text.len());
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

#[cfg(test)]
mod tests;
