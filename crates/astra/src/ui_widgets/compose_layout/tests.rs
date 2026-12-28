use super::*;
use astra_widgets::ViewNode;

fn viewport(width: f32, height: f32) -> Constraints {
    Constraints {
        max_width: width,
        max_height: height,
    }
}

fn collect_labels(node: &ViewNode, out: &mut Vec<String>) {
    if let Some(label) = &node.label {
        out.push(label.to_string());
    }
    for child in &node.children {
        collect_labels(child, out);
    }
}

#[test]
fn box_with_constraints_classifies_material_breakpoints() {
    let compact = BoxConstraintsScope::from_constraints(viewport(599.9, 800.0));
    assert!(compact.is_compact());
    assert!(!compact.is_medium());
    assert!(!compact.is_expanded());

    let medium_low = BoxConstraintsScope::from_constraints(viewport(600.0, 800.0));
    assert!(!medium_low.is_compact());
    assert!(medium_low.is_medium());
    assert!(!medium_low.is_expanded());

    let medium_high = BoxConstraintsScope::from_constraints(viewport(839.9, 800.0));
    assert!(medium_high.is_medium());
    assert!(!medium_high.is_expanded());

    let expanded = BoxConstraintsScope::from_constraints(viewport(840.0, 800.0));
    assert!(!expanded.is_compact());
    assert!(!expanded.is_medium());
    assert!(expanded.is_expanded());

    let chosen = box_with_constraints(viewport(920.0, 640.0), |scope| {
        let label = if scope.is_expanded() {
            "3-col"
        } else if scope.is_medium() {
            "2-col"
        } else {
            "1-col"
        };
        txt!("{}", label)
    });
    let mut id = 1;
    let node = chosen.into_node(&mut id);
    assert_eq!(node.label.as_deref(), Some("3-col"));
}

#[test]
fn flow_row_items_wraps_and_emits_expand_indicator_chip() {
    let theme = ThemeTokens::dark();
    let config = FlowConfig {
        horizontal_spacing: 6.0,
        vertical_spacing: 8.0,
        max_items_per_line: Some(3),
        max_lines: Some(2),
        overflow: FlowOverflow::ExpandIndicator,
    };
    let tags: Vec<_> = (1..=8).map(|i| txt!("Tag {}", i)).collect();
    let view = flow_row_items(&theme, config, tags);

    let mut id = 1;
    let root = view.into_node(&mut id);
    assert_eq!(root.children.len(), 2, "should wrap into 2 rows");
    assert_eq!(root.children[0].children.len(), 3, "first row has 3 items");
    assert_eq!(
        root.children[1].children.len(),
        4,
        "second row has 3 items plus +2 more chip"
    );

    let mut labels = Vec::new();
    collect_labels(&root, &mut labels);
    assert!(labels.iter().any(|l| l == "+2 more"));
    assert!(!labels.iter().any(|l| l == "Tag 7"));

    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    let render_tags: Vec<_> = (1..=8).map(|i| txt!("Tag {}", i)).collect();
    app.mount_and_render(
        flow_row_items(&theme, config, render_tags),
        viewport(640.0, 320.0),
    );
    assert!(!app.display_list().commands.is_empty());
}

#[test]
fn flow_row_items_clips_without_indicator_when_configured() {
    let theme = ThemeTokens::dark();
    let config = FlowConfig {
        horizontal_spacing: 6.0,
        vertical_spacing: 6.0,
        max_items_per_line: Some(2),
        max_lines: Some(2),
        overflow: FlowOverflow::Clip,
    };
    let items: Vec<_> = (1..=7).map(|i| txt!("Item {}", i)).collect();
    let view = flow_row_items(&theme, config, items);

    let mut id = 1;
    let root = view.into_node(&mut id);
    assert_eq!(root.children.len(), 2);
    assert_eq!(root.children[0].children.len(), 2);
    assert_eq!(root.children[1].children.len(), 2);

    let mut labels = Vec::new();
    collect_labels(&root, &mut labels);
    assert!(!labels.iter().any(|l| l.contains("more")));
}

#[test]
fn flow_column_items_partitions_into_columns_with_overflow_chip() {
    let theme = ThemeTokens::dark();
    let config = FlowConfig {
        horizontal_spacing: 12.0,
        vertical_spacing: 4.0,
        max_items_per_line: Some(2),
        max_lines: Some(2),
        overflow: FlowOverflow::ExpandIndicator,
    };
    let items: Vec<_> = (1..=5).map(|i| txt!("ColItem {}", i)).collect();
    let view = flow_column_items(&theme, config, items);

    let mut id = 1;
    let root = view.into_node(&mut id);
    assert_eq!(root.children.len(), 2, "should partition into 2 columns");
    assert_eq!(root.children[0].children.len(), 2);
    assert_eq!(root.children[1].children.len(), 3);

    let mut labels = Vec::new();
    collect_labels(&root, &mut labels);
    assert!(labels.iter().any(|l| l == "+1 more"));

    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    let render_items: Vec<_> = (1..=5).map(|i| txt!("ColItem {}", i)).collect();
    app.mount_and_render(
        flow_column_items(&theme, config, render_items),
        viewport(640.0, 320.0),
    );
    assert!(!app.display_list().commands.is_empty());
}

#[test]
fn resolve_sticky_header_handles_empty_before_first_and_last_section() {
    let empty = resolve_sticky_header(50.0, &[], 40.0);
    assert_eq!(
        empty,
        StickyHeaderState {
            active_index: None,
            push_offset_y: 0.0,
        }
    );

    let offsets = [100.0, 300.0, 520.0];
    let before = resolve_sticky_header(40.0, &offsets, 40.0);
    assert_eq!(before.active_index, None);
    assert_eq!(before.push_offset_y, 0.0);

    let last = resolve_sticky_header(600.0, &offsets, 40.0);
    assert_eq!(last.active_index, Some(2));
    assert_eq!(last.push_offset_y, 0.0);
}

#[test]
fn resolve_sticky_header_pins_and_pushes_smoothly_on_next_section() {
    let offsets = [0.0, 200.0, 450.0];
    let header_height = 40.0;

    let pinned = resolve_sticky_header(120.0, &offsets, header_height);
    assert_eq!(pinned.active_index, Some(0));
    assert_eq!(pinned.push_offset_y, 0.0);

    let contact = resolve_sticky_header(160.0, &offsets, header_height);
    assert_eq!(contact.active_index, Some(0));
    assert_eq!(contact.push_offset_y, 0.0);

    let halfway = resolve_sticky_header(180.0, &offsets, header_height);
    assert_eq!(halfway.active_index, Some(0));
    assert!((halfway.push_offset_y - (-20.0)).abs() < 1e-4);

    let nearly_gone = resolve_sticky_header(195.0, &offsets, header_height);
    assert_eq!(nearly_gone.active_index, Some(0));
    assert!((nearly_gone.push_offset_y - (-35.0)).abs() < 1e-4);

    let handed_off = resolve_sticky_header(200.0, &offsets, header_height);
    assert_eq!(handed_off.active_index, Some(1));
    assert_eq!(handed_off.push_offset_y, 0.0);
}

#[test]
fn sticky_header_section_mounts_and_renders_pinned_and_pushed() {
    let theme = ThemeTokens::dark();
    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    app.mount_and_render(
        col![12.0;
            sticky_header_section(&theme, "Pinned Section", 0.0, txt!("Row A")),
            sticky_header_section(&theme, "Pushed Section", -18.0, txt!("Row B")),
        ],
        viewport(640.0, 360.0),
    );
    assert!(!app.display_list().commands.is_empty());
}

#[test]
fn compute_baseline_offsets_and_baseline_aligned_row_align_mixed_sizes() {
    assert!(compute_baseline_offsets(&[], BaselineAlignMode::FirstBaseline).is_empty());
    assert_eq!(
        compute_baseline_offsets(&[16.0, 16.0], BaselineAlignMode::FirstBaseline),
        vec![0.0, 0.0]
    );

    let sizes = [32.0, 16.0, 12.0];
    let first = compute_baseline_offsets(&sizes, BaselineAlignMode::FirstBaseline);
    assert_eq!(first.len(), 3);
    assert!((first[0] - 0.0).abs() < 1e-4);
    assert!((first[1] - 12.8).abs() < 1e-4);
    assert!((first[2] - 16.0).abs() < 1e-4);

    let last = compute_baseline_offsets(&sizes, BaselineAlignMode::LastBaseline);
    assert!((last[0] - 0.0).abs() < 1e-4);
    assert!((last[1] - 16.0).abs() < 1e-4);
    assert!((last[2] - 20.0).abs() < 1e-4);

    let row_view = baseline_aligned_row(
        8.0,
        &[(32.0, "99"), (16.0, "ms"), (12.0, "p95")],
        BaselineAlignMode::FirstBaseline,
    );
    let mut id = 1;
    let root = row_view.into_node(&mut id);
    assert_eq!(root.children.len(), 3);
    assert_eq!(root.children[0].modifiers.padding_edges, Some([0.0, 0.0, 0.0, 0.0]));
    assert_eq!(
        root.children[1].modifiers.padding_edges,
        Some([12.8, 0.0, 0.0, 0.0])
    );
    assert_eq!(
        root.children[2].modifiers.padding_edges,
        Some([16.0, 0.0, 0.0, 0.0])
    );

    let theme = ThemeTokens::dark();
    let mut app = AstraApp::new(theme, StyleSheet::default());
    app.mount_and_render(
        baseline_aligned_row(
            8.0,
            &[(32.0, "99"), (16.0, "ms"), (12.0, "p95")],
            BaselineAlignMode::LastBaseline,
        ),
        viewport(480.0, 120.0),
    );
    assert!(!app.display_list().commands.is_empty());
}
