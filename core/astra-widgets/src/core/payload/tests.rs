use super::*;

#[test]
fn control_state_roundtrips_all_interactive_variants() {
    let cases = vec![
        ("SegmentedControl", "1\x1fA\x1fB\x1fC", None),
        ("RadioGroup", "2\x1fX\x1fY\x1fZ", None),
        ("TabRow", "0\x1fOne\x1fTwo", None),
        ("DropdownSelect", "1\x1f0\x1fPick\x1fLow\x1fHigh", None),
        ("Spinbox", "12\x1f0\x1f20\x1f2", None),
        ("DragValue", "5.5\x1f0\x1f10\x1f0.5\x1fpx", None),
        ("RangeSlider", "0.2000..0.8000", None),
        ("Knob", "0.7500", None),
        ("Chip", "Rust", Some(true)),
    ];
    for (kind, raw, sel) in cases {
        let state = ControlState::from_node_parts(kind, raw, sel).expect("parsed");
        if kind != "Chip" {
            let encoded = state.encode_label().expect("encoded");
            let reparsed = ControlState::from_node_parts(kind, &encoded, sel).expect("reparsed");
            assert_eq!(state, reparsed, "roundtrip mismatch for {kind}");
        } else {
            assert_eq!(state, ControlState::Chip { selected: true });
        }
    }
}

#[test]
fn widget_kind_roundtrips_built_ins_and_custom() {
    for tag in [
        "VStack",
        "HStack",
        "Button",
        "TextField",
        "SegmentedControl",
        "DropdownSelect",
        "RadioGroup",
        "TabRow",
        "Canvas",
        "Spinbox",
        "RangeSlider",
        "Knob",
        "DragValue",
        "Chip",
        "MyCustomWidget",
    ] {
        let k = WidgetKind::parse(tag);
        assert_eq!(k.as_str(), tag);
    }
    assert!(WidgetKind::SegmentedControl.is_focusable_control());
    assert!(WidgetKind::TextEditor.is_text_input());
    assert!(WidgetKind::LazyColumn.is_scroll_container());
    assert!(!WidgetKind::Text.is_focusable_control());
}
