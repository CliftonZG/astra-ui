//! Unit/integration tests derived from cross-framework text/BiDi benchmark edge cases.
//!
//! Covers the pure layout/shaping/BiDi subset testable headlessly on any OS.

use astra_text::{
    layout_visual_runs, logical_index_at_visual_x, visual_caret_x, visual_selection_spans,
    FontStyle, TextDirection, TextEngine,
};

#[test]
fn hebrew_in_ltr_moves_visually_left_and_selects_single_letter() {
    let mut engine = TextEngine::new();
    if !engine.has_fonts() {
        return;
    }
    let text = "abc שלום xyz";
    let heb_start = text.find('ש').expect("hebrew start");
    let first_char_end = heb_start + 'ש'.len_utf8();
    let second_char_end = first_char_end + 'ל'.len_utf8();

    let x0 = visual_caret_x(
        text,
        heb_start,
        TextDirection::Ltr,
        FontStyle::Sans,
        14.0,
        &mut engine,
    );
    let x1 = visual_caret_x(
        text,
        first_char_end,
        TextDirection::Ltr,
        FontStyle::Sans,
        14.0,
        &mut engine,
    );
    let x2 = visual_caret_x(
        text,
        second_char_end,
        TextDirection::Ltr,
        FontStyle::Sans,
        14.0,
        &mut engine,
    );

    assert!(
        x1 < x0,
        "advancing into Hebrew inside LTR must move visually left ({x1} < {x0})"
    );
    assert!(
        x2 < x1,
        "advancing again inside Hebrew must keep moving visually left ({x2} < {x1})"
    );

    let sel = visual_selection_spans(
        text,
        first_char_end,
        second_char_end,
        TextDirection::Ltr,
        FontStyle::Sans,
        14.0,
        &mut engine,
    );
    assert_eq!(sel.len(), 1);
    assert!(sel[0].1 > 0.0);
    assert!(
        sel[0].0 < x1,
        "single-letter selection must lie to the left of x1"
    );
}

#[test]
fn latin_and_digits_inside_rtl_paragraph_order_visually_ltr() {
    let mut engine = TextEngine::new();
    if !engine.has_fonts() {
        return;
    }
    let text = "שלום abc 123 עולם";
    let spans = layout_visual_runs(text, TextDirection::Rtl, FontStyle::Sans, 14.0, &mut engine);
    assert!(spans.len() >= 3);

    let a_idx = text.find('a').expect("latin a");
    let b_idx = text.find('b').expect("latin b");
    let d1_idx = text.find('1').expect("digit 1");
    let d2_idx = text.find('2').expect("digit 2");

    let xa = visual_caret_x(
        text,
        a_idx,
        TextDirection::Rtl,
        FontStyle::Sans,
        14.0,
        &mut engine,
    );
    let xb = visual_caret_x(
        text,
        b_idx,
        TextDirection::Rtl,
        FontStyle::Sans,
        14.0,
        &mut engine,
    );
    let x1 = visual_caret_x(
        text,
        d1_idx,
        TextDirection::Rtl,
        FontStyle::Sans,
        14.0,
        &mut engine,
    );
    let x2 = visual_caret_x(
        text,
        d2_idx,
        TextDirection::Rtl,
        FontStyle::Sans,
        14.0,
        &mut engine,
    );

    assert!(
        xb > xa,
        "Latin inside RTL must progress visually right ({xb} > {xa})"
    );
    assert!(
        x2 > x1,
        "Digits inside RTL must progress visually right ({x2} > {x1})"
    );
}

#[test]
fn explicit_rtl_line_click_past_left_edge_and_caret_at_logical_end() {
    let mut engine = TextEngine::new();
    if !engine.has_fonts() {
        return;
    }
    let text = "שלום עולם";
    let spans = layout_visual_runs(text, TextDirection::Rtl, FontStyle::Sans, 14.0, &mut engine);
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].direction, TextDirection::Rtl);

    let logical_start_x = visual_caret_x(
        text,
        0,
        TextDirection::Rtl,
        FontStyle::Sans,
        14.0,
        &mut engine,
    );
    let logical_end_x = visual_caret_x(
        text,
        text.len(),
        TextDirection::Rtl,
        FontStyle::Sans,
        14.0,
        &mut engine,
    );

    assert!(
        logical_end_x <= 1e-3,
        "logical end caret on explicit RTL line must sit at left edge (got {logical_end_x})"
    );
    assert!(
        logical_start_x > logical_end_x,
        "logical start caret must sit to the right of logical end ({logical_start_x} > {logical_end_x})"
    );

    let click_past_left = logical_index_at_visual_x(
        text,
        -40.0,
        TextDirection::Rtl,
        FontStyle::Sans,
        14.0,
        &mut engine,
    );
    assert_eq!(click_past_left, text.len());

    let click_past_right = logical_index_at_visual_x(
        text,
        logical_start_x + 40.0,
        TextDirection::Rtl,
        FontStyle::Sans,
        14.0,
        &mut engine,
    );
    assert_eq!(click_past_right, 0);
}

#[test]
fn can_shape_cjk_han_character() {
    let mut engine = TextEngine::new();
    if !engine.has_fonts() {
        return;
    }
    let shaped = engine.shape_line("汉", FontStyle::Sans, 16.0, 2.0);
    // Minimal CI images may lack CJK fonts entirely. Empty `glyphs` means no
    // installed font covers this Han character on this host, so skip; where CJK
    // coverage exists the fallback chain must produce positive-width glyphs.
    if shaped.glyphs.is_empty() {
        return;
    }
    assert!(shaped.width > 0.0);
}
