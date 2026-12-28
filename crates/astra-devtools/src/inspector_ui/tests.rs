use super::*;

fn sample_tree() -> InspectorNode {
    InspectorNode::new(1, "Root", BoxModelSnapshot::new(0.0, 0.0, 800.0, 600.0))
        .with_label("app-root")
        .with_children(vec![
            InspectorNode::new(
                2,
                "Panel",
                BoxModelSnapshot::new(20.0, 20.0, 300.0, 200.0)
                    .with_padding([10.0, 12.0, 10.0, 12.0])
                    .with_margin([4.0, 8.0, 4.0, 8.0])
                    .with_corner_radius(8.0),
            )
            .with_label("sidebar")
            .with_children(vec![
                InspectorNode::new(
                    3,
                    "Button",
                    BoxModelSnapshot::new(40.0, 40.0, 100.0, 36.0).with_corner_radius(6.0),
                )
                .with_label("save-btn"),
                InspectorNode::new(
                    4,
                    "Badge",
                    BoxModelSnapshot::new(100.0, 50.0, 60.0, 24.0).with_corner_radius(12.0),
                )
                .with_label("overlap-badge"),
            ]),
        ])
}

#[test]
fn box_model_content_and_outer_rects() {
    let bm = BoxModelSnapshot::new(50.0, 40.0, 200.0, 100.0)
        .with_padding([10.0, 15.0, 20.0, 5.0])
        .with_margin([6.0, 8.0, 10.0, 4.0])
        .with_corner_radius(12.0);

    assert_eq!(
        bm.content_rect(),
        InspectorRect::new(55.0, 50.0, 180.0, 70.0)
    );
    assert_eq!(
        bm.outer_rect(),
        InspectorRect::new(46.0, 34.0, 212.0, 116.0)
    );
    assert_eq!(bm.corner_radius, 12.0);
}

#[test]
fn box_model_content_rect_clamps_excessive_padding() {
    let bm = BoxModelSnapshot::new(0.0, 0.0, 20.0, 10.0).with_padding([15.0, 15.0, 15.0, 15.0]);
    let content = bm.content_rect();
    assert_eq!(content.width, 0.0);
    assert_eq!(content.height, 0.0);
}

#[test]
fn inspector_node_hit_test_returns_deepest_topmost_node() {
    let tree = sample_tree();
    // Overlap between Button (3) and Badge (4): Badge is later in paint order.
    assert_eq!(tree.hit_test(110.0, 55.0), Some(4));
    // Inside Button (3) only.
    assert_eq!(tree.hit_test(50.0, 50.0), Some(3));
    // Inside Panel (2) outside children.
    assert_eq!(tree.hit_test(250.0, 180.0), Some(2));
    // Inside Root (1) outside Panel.
    assert_eq!(tree.hit_test(700.0, 500.0), Some(1));
    // Outside Root entirely.
    assert_eq!(tree.hit_test(900.0, 900.0), None);
}

#[test]
fn inspector_node_find_by_id_locates_nested_nodes() {
    let tree = sample_tree();
    let btn = tree.find_by_id(3).expect("should find nested button");
    assert_eq!(btn.kind, "Button");
    assert_eq!(btn.label.as_deref(), Some("save-btn"));
    assert!(tree.find_by_id(999).is_none());
}

#[test]
fn parse_key_value_patch_handles_comments_aliases_and_invalid_lines() {
    let input = "\
        # Live theme overrides\n\
        // Comment line\n\
        accent_hex = #3b82f6\n\
        background = #111\n\
        surface_hex = 1e293bcc\n\
        foreground = #f8fafc\n\
        button_radius = 10.5\n\
        default_font_size = 15.0\n\
        unknown_key = ignored\n\
        malformed_line_without_equals\n\
    ";
    let patch = parse_key_value_patch(input);
    assert_eq!(patch.accent_hex.as_deref(), Some("#3B82F6"));
    assert_eq!(patch.background_hex.as_deref(), Some("#111111"));
    assert_eq!(patch.surface_hex.as_deref(), Some("#1E293BCC"));
    assert_eq!(patch.foreground_hex.as_deref(), Some("#F8FAFC"));
    assert_eq!(patch.button_radius, Some(10.5));
    assert_eq!(patch.default_font_size, Some(15.0));
    assert_eq!(patch.override_count(), 6);
}

#[test]
fn apply_hex_color_supports_rgb_rgba_rrggbb_rrggbbaa() {
    assert_eq!(apply_hex_color("#0f8"), Some([0x00, 0xFF, 0x88, 0xFF]));
    assert_eq!(apply_hex_color("#0f8a"), Some([0x00, 0xFF, 0x88, 0xAA]));
    assert_eq!(apply_hex_color("#3B82F6"), Some([0x3B, 0x82, 0xF6, 0xFF]));
    assert_eq!(apply_hex_color("3b82f680"), Some([0x3B, 0x82, 0xF6, 0x80]));
    assert_eq!(apply_hex_color("#ZZZZZZ"), None);
    assert_eq!(apply_hex_color("#12345"), None);
}

#[test]
fn devtools_inspector_state_select_patch_and_summary() {
    let tree = sample_tree();
    let mut state = DevToolsInspectorState::new();
    assert!(!state.enabled);
    assert_eq!(
        state.format_summary(),
        "DevToolsInspector[status=off, selected=none, hovered=none, overrides=0]"
    );

    assert!(state.toggle());
    assert_eq!(state.select_at(&tree, 50.0, 50.0), Some(3));
    assert_eq!(state.hover_at(&tree, 110.0, 55.0), Some(4));
    state.apply_patch_text("accent_hex = #ff5500\nbutton_radius = 8\n");

    assert_eq!(state.selected_id, Some(3));
    assert_eq!(state.hovered_id, Some(4));
    assert_eq!(state.pending_patch.accent_hex.as_deref(), Some("#FF5500"));
    assert_eq!(state.pending_patch.button_radius, Some(8.0));
    assert_eq!(
        state.format_summary(),
        "DevToolsInspector[status=on, selected=#3, hovered=#4, overrides=2]"
    );
}
