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
