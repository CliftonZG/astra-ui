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
mod tests {
    use super::*;

    #[test]
    fn pure_ltr_caret_hit_test_and_selection() {
        let mut engine = TextEngine::new();
        let text = "Hello World";
        let spans = layout_visual_runs(
            text,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].logical_start, 0);
        assert_eq!(spans[0].logical_end, text.len());
        assert_eq!(spans[0].direction, TextDirection::Ltr);
        assert_eq!(spans[0].x_start, 0.0);
        assert!(spans[0].width > 0.0);

        let mut prev_x = -1.0_f32;
        for (idx, _) in text.char_indices() {
            let x = visual_caret_x(
                text,
                idx,
                TextDirection::Auto,
                FontStyle::Sans,
                14.0,
                &mut engine,
            );
            assert!(
                x > prev_x,
                "LTR caret x must increase monotonically at idx={idx}"
            );
            let hit = logical_index_at_visual_x(
                text,
                x,
                TextDirection::Auto,
                FontStyle::Sans,
                14.0,
                &mut engine,
            );
            assert_eq!(hit, idx, "LTR hit-test round-trip failed at idx={idx}");
            prev_x = x;
        }
        let end_x = visual_caret_x(
            text,
            text.len(),
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        assert!((end_x - spans[0].width).abs() < 1e-3);
        assert_eq!(
            logical_index_at_visual_x(
                text,
                -5.0,
                TextDirection::Auto,
                FontStyle::Sans,
                14.0,
                &mut engine
            ),
            0
        );
        assert_eq!(
            logical_index_at_visual_x(
                text,
                end_x + 50.0,
                TextDirection::Auto,
                FontStyle::Sans,
                14.0,
                &mut engine
            ),
            text.len()
        );

        let sel = visual_selection_spans(
            text,
            6,
            11,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        assert_eq!(sel.len(), 1);
        let x6 = visual_caret_x(
            text,
            6,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        assert!((sel[0].0 - x6).abs() < 1e-3);
        assert!((sel[0].0 + sel[0].1 - end_x).abs() < 1e-3);
    }

    #[test]
    fn pure_arabic_rtl_caret_moves_right_to_left_and_hit_tests() {
        let mut engine = TextEngine::new();
        let text = "مرحبا";
        let spans = layout_visual_runs(
            text,
            TextDirection::Auto,
            FontStyle::Sans,
            16.0,
            &mut engine,
        );
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].direction, TextDirection::Rtl);
        assert_eq!(spans[0].logical_start, 0);
        assert_eq!(spans[0].logical_end, text.len());
        let total_w = spans[0].width;
        assert!(total_w > 0.0);

        // Logical start (0) is on the visual right edge; logical end is at visual x=0.
        let x_start = visual_caret_x(
            text,
            0,
            TextDirection::Auto,
            FontStyle::Sans,
            16.0,
            &mut engine,
        );
        let x_end = visual_caret_x(
            text,
            text.len(),
            TextDirection::Auto,
            FontStyle::Sans,
            16.0,
            &mut engine,
        );
        assert!((x_start - total_w).abs() < 1e-3);
        assert!(x_end.abs() < 1e-3);

        // Caret X decreases monotonically as logical byte index advances in pure RTL.
        let mut prev_x = total_w + 1.0;
        for (idx, _) in text.char_indices() {
            let x = visual_caret_x(
                text,
                idx,
                TextDirection::Auto,
                FontStyle::Sans,
                16.0,
                &mut engine,
            );
            assert!(
                x <= prev_x,
                "RTL caret x must decrease monotonically at idx={idx}"
            );
            prev_x = x;
        }

        // Far-left hit maps to logical_end; far-right hit maps to logical_start (0).
        assert_eq!(
            logical_index_at_visual_x(
                text,
                -10.0,
                TextDirection::Auto,
                FontStyle::Sans,
                16.0,
                &mut engine
            ),
            text.len()
        );
        assert_eq!(
            logical_index_at_visual_x(
                text,
                total_w + 10.0,
                TextDirection::Auto,
                FontStyle::Sans,
                16.0,
                &mut engine
            ),
            0
        );

        // Selection of first 2 Arabic chars ("مر", bytes 0..4) sits on the visual right side.
        let sel = visual_selection_spans(
            text,
            0,
            4,
            TextDirection::Auto,
            FontStyle::Sans,
            16.0,
            &mut engine,
        );
        assert_eq!(sel.len(), 1);
        assert!((sel[0].0 + sel[0].1 - total_w).abs() < 1e-3);
        assert!(sel[0].1 > 0.0 && sel[0].1 < total_w);
    }

    #[test]
    fn mixed_bidi_layout_caret_hit_test_and_disjoint_selection() {
        let mut engine = TextEngine::new();
        let text = "مرحبا Hello 123";
        let spans = layout_visual_runs(
            text,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );

        // Expected visual left-to-right order under RTL base:
        // "123" (17..20, LTR) | " " (16..17, RTL) | "Hello" (11..16, LTR) | "مرحبا " (0..11, RTL)
        assert_eq!(spans.len(), 4);
        assert_eq!(&text[spans[0].logical_start..spans[0].logical_end], "123");
        assert_eq!(spans[0].direction, TextDirection::Ltr);
        assert_eq!(&text[spans[1].logical_start..spans[1].logical_end], " ");
        assert_eq!(spans[1].direction, TextDirection::Rtl);
        assert_eq!(&text[spans[2].logical_start..spans[2].logical_end], "Hello");
        assert_eq!(spans[2].direction, TextDirection::Ltr);
        assert_eq!(
            &text[spans[3].logical_start..spans[3].logical_end],
            "مرحبا "
        );
        assert_eq!(spans[3].direction, TextDirection::Rtl);

        // Spans tile [0, total_width] contiguously left-to-right.
        for pair in spans.windows(2) {
            assert!((pair[0].x_start + pair[0].width - pair[1].x_start).abs() < 1e-3);
        }

        // Caret at logical 0 is at the visual right edge of the Arabic run.
        let total_w = spans[3].x_start + spans[3].width;
        let x0 = visual_caret_x(
            text,
            0,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        assert!((x0 - total_w).abs() < 1e-3);

        // Caret inside "Hello" (bytes 11..16) moves left-to-right within spans[2].
        let x_h = visual_caret_x(
            text,
            11,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        let x_e = visual_caret_x(
            text,
            12,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        let x_l = visual_caret_x(
            text,
            13,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        assert!((x_h - spans[2].x_start).abs() < 1e-3);
        assert!(x_h < x_e && x_e < x_l);

        // Hit-testing inside "Hello" and "123" lands on the right logical offsets.
        let hit_e = logical_index_at_visual_x(
            text,
            x_e,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        assert_eq!(hit_e, 12);
        let x_2 = visual_caret_x(
            text,
            18,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        let hit_2 = logical_index_at_visual_x(
            text,
            x_2,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        assert_eq!(hit_2, 18);

        // Disjoint selection: logical bytes 4..14 ("حبا Hel") selects the left portion of
        // "Hello" (spans[2]) and the left portion of "مرحبا " (spans[3]), leaving an
        // unselected gap over "lo" between them!
        let disjoint = visual_selection_spans(
            text,
            4,
            14,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        assert_eq!(
            disjoint.len(),
            2,
            "expected 2 disjoint visual selection segments, got {disjoint:?}"
        );
        assert!(disjoint[0].0 < disjoint[1].0);
        assert!(
            disjoint[0].0 + disjoint[0].1 < disjoint[1].0,
            "expected visual gap between disjoint segments: {disjoint:?}"
        );

        // Inverted selection (14..4) produces identical visual segments.
        let inverted = visual_selection_spans(
            text,
            14,
            4,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        assert_eq!(disjoint, inverted);

        // Full selection merges all 4 touching runs into 1 continuous rectangle [0, total_w].
        let full = visual_selection_spans(
            text,
            0,
            text.len(),
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        assert_eq!(full.len(), 1);
        assert!(full[0].0.abs() < 1e-3);
        assert!((full[0].1 - total_w).abs() < 1e-3);
    }

    #[test]
    fn empty_and_mid_utf8_indices_never_panic() {
        let mut engine = TextEngine::new();
        assert!(
            layout_visual_runs("", TextDirection::Auto, FontStyle::Sans, 14.0, &mut engine)
                .is_empty()
        );
        assert_eq!(
            visual_caret_x(
                "",
                5,
                TextDirection::Auto,
                FontStyle::Sans,
                14.0,
                &mut engine
            ),
            0.0
        );
        assert_eq!(
            logical_index_at_visual_x(
                "",
                10.0,
                TextDirection::Auto,
                FontStyle::Sans,
                14.0,
                &mut engine
            ),
            0
        );
        assert!(visual_selection_spans(
            "",
            0,
            5,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine
        )
        .is_empty());

        // Mid-codepoint byte index (byte 1 is inside 2-byte 'م') clamps safely to 0.
        let x_mid = visual_caret_x(
            "مرحبا",
            1,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        let x_zero = visual_caret_x(
            "مرحبا",
            0,
            TextDirection::Auto,
            FontStyle::Sans,
            14.0,
            &mut engine,
        );
        assert!((x_mid - x_zero).abs() < 1e-3);
    }
}
