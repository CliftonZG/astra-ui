//! Unit tests for [`super::solve_flex`].

use super::*;
use crate::layout::LayoutNode;
use crate::tokens::{Edges, Length};

#[test]
fn spacer_and_flex_grow_push_trailing_child_to_end() {
    let mut tree = LayoutTree::new();
    let mut root = LayoutNode::flex(1, FlexDirection::Row, 8.0);
    root.width = Length::Fill;
    tree.insert(root);
    tree.insert(LayoutNode::leaf(2, 60.0, 30.0));
    tree.insert(LayoutNode::spacer(3));
    tree.insert(LayoutNode::leaf(4, 80.0, 30.0));
    tree.attach_child(1, 2);
    tree.attach_child(1, 3);
    tree.attach_child(1, 4);

    tree.compute_layout(
        1,
        Constraints {
            max_width: 400.0,
            max_height: 100.0,
        },
    );
    assert_eq!(tree.rect(2).unwrap().x, 0.0);
    assert_eq!(tree.rect(3).unwrap().width, 244.0); // 400 - 60 - 80 - 16
    assert_eq!(tree.rect(4).unwrap().x, 320.0); // 400 - 80
}

#[test]
fn justify_center_align_center_and_stretch() {
    let mut tree = LayoutTree::new();
    let root = LayoutNode::flex(1, FlexDirection::Row, 10.0)
        .with_justify(JustifyContent::Center)
        .with_align_items(AlignItems::Center);
    tree.insert(root);
    tree.insert(LayoutNode::leaf(2, 40.0, 20.0));
    tree.insert(LayoutNode::leaf(3, 50.0, 60.0));
    tree.attach_child(1, 2);
    tree.attach_child(1, 3);

    tree.compute_layout(
        1,
        Constraints {
            max_width: 300.0,
            max_height: 100.0,
        },
    );
    // Total main = 40 + 10 + 50 = 100, leftover = 200 -> start = 100.
    assert_eq!(tree.rect(2).unwrap().x, 100.0);
    // Cross height = 60, child 2 height = 20 -> centered y = 20.
    assert_eq!(tree.rect(2).unwrap().y, 20.0);
    assert_eq!(tree.rect(3).unwrap().x, 150.0);
}

#[test]
fn stack_respects_justify_and_align_centering() {
    let mut tree = LayoutTree::new();
    let mut box_node = LayoutNode::stack(1)
        .with_justify(JustifyContent::Center)
        .with_align_items(AlignItems::Center);
    box_node.width = Length::Px(100.0);
    box_node.height = Length::Px(60.0);
    tree.insert(box_node);
    tree.insert(LayoutNode::leaf(2, 20.0, 16.0));
    tree.attach_child(1, 2);

    tree.compute_layout(
        1,
        Constraints {
            max_width: 200.0,
            max_height: 200.0,
        },
    );
    let r = tree.rect(2).unwrap();
    assert_eq!((r.x, r.y), (40.0, 22.0));
}

#[test]
fn row_with_explicit_height_centers_shorter_child_vertically() {
    let mut tree = LayoutTree::new();
    let mut row =
        LayoutNode::flex(1, FlexDirection::Row, 0.0).with_align_items(AlignItems::Center);
    row.width = Length::Px(40.0);
    row.height = Length::Px(36.0);
    tree.insert(row);
    tree.insert(LayoutNode::leaf(2, 2.5, 24.0));
    tree.insert(LayoutNode::spacer(3));
    tree.attach_child(1, 2);
    tree.attach_child(1, 3);

    tree.compute_layout(
        1,
        Constraints {
            max_width: 100.0,
            max_height: 100.0,
        },
    );
    let bar = tree.rect(2).unwrap();
    assert_eq!((bar.x, bar.y), (0.0, 6.0));
}

#[test]
fn flex_wrap_breaks_children_onto_second_line() {
    let mut tree = LayoutTree::new();
    let root = LayoutNode::flex(1, FlexDirection::Row, 10.0).with_flex_wrap(FlexWrap::Wrap);
    tree.insert(root);
    tree.insert(LayoutNode::leaf(2, 100.0, 30.0));
    tree.insert(LayoutNode::leaf(3, 100.0, 30.0));
    tree.insert(LayoutNode::leaf(4, 100.0, 30.0));
    tree.attach_child(1, 2);
    tree.attach_child(1, 3);
    tree.attach_child(1, 4);

    tree.compute_layout(
        1,
        Constraints {
            max_width: 240.0,
            max_height: 200.0,
        },
    );
    assert_eq!(tree.rect(2).unwrap().y, 0.0);
    assert_eq!(tree.rect(3).unwrap().x, 110.0);
    assert_eq!(tree.rect(3).unwrap().y, 0.0);
    assert_eq!(tree.rect(4).unwrap().x, 0.0);
    assert_eq!(tree.rect(4).unwrap().y, 40.0);
}

#[test]
fn min_and_max_size_constraints_clamp_resolved_rect() {
    let mut tree = LayoutTree::new();
    let leaf = LayoutNode::leaf(1, 20.0, 10.0)
        .with_min_size(80.0, 40.0)
        .with_max_size(120.0, 50.0);
    tree.insert(leaf);
    tree.compute_layout(
        1,
        Constraints {
            max_width: 400.0,
            max_height: 400.0,
        },
    );
    let r = tree.rect(1).unwrap();
    assert_eq!((r.width, r.height), (80.0, 40.0));

    let big = LayoutNode::leaf(2, 500.0, 300.0).with_max_size(120.0, 50.0);
    tree.insert(big);
    tree.compute_layout(
        2,
        Constraints {
            max_width: 400.0,
            max_height: 400.0,
        },
    );
    let r2 = tree.rect(2).unwrap();
    assert_eq!((r2.width, r2.height), (120.0, 50.0));
}

#[test]
fn flex_shrink_reduces_overflowing_children_proportionally_with_min_floor() {
    let mut tree = LayoutTree::new();
    tree.insert(LayoutNode::flex(1, FlexDirection::Row, 0.0));
    tree.insert(
        LayoutNode::leaf(2, 200.0, 30.0)
            .with_flex_shrink(1.0)
            .with_min_size(150.0, 0.0),
    );
    tree.insert(LayoutNode::leaf(3, 200.0, 30.0).with_flex_shrink(1.0));
    tree.attach_child(1, 2);
    tree.attach_child(1, 3);

    // Total base = 400, max = 260 -> overflow = 140.
    // Child 2 hits min_width=150 (shrinks 50), Child 3 absorbs remaining 90 -> 110.
    tree.compute_layout(
        1,
        Constraints {
            max_width: 260.0,
            max_height: 100.0,
        },
    );
    let r2 = tree.rect(2).unwrap();
    let r3 = tree.rect(3).unwrap();
    assert!((r2.width - 150.0).abs() < 1e-3);
    assert!((r3.width - 110.0).abs() < 1e-3);
    assert!((r3.x - 150.0).abs() < 1e-3);
}

#[test]
fn flex_basis_overrides_measured_main_size_and_combines_with_grow() {
    let mut tree = LayoutTree::new();
    let mut root = LayoutNode::flex(1, FlexDirection::Row, 0.0);
    root.width = Length::Fill;
    tree.insert(root);
    tree.insert(LayoutNode::leaf(2, 20.0, 30.0).with_flex_basis(100.0));
    tree.insert(
        LayoutNode::leaf(3, 20.0, 30.0)
            .with_flex_basis(50.0)
            .with_flex_grow(1.0),
    );
    tree.attach_child(1, 2);
    tree.attach_child(1, 3);

    tree.compute_layout(
        1,
        Constraints {
            max_width: 300.0,
            max_height: 100.0,
        },
    );
    assert_eq!(tree.rect(2).unwrap().width, 100.0);
    assert_eq!(tree.rect(3).unwrap().x, 100.0);
    assert_eq!(tree.rect(3).unwrap().width, 200.0);
}

#[test]
fn margin_reserves_outer_space_in_flex_placement_and_container_sizing() {
    let mut tree = LayoutTree::new();
    tree.insert(LayoutNode::flex(1, FlexDirection::Row, 0.0));
    tree.insert(LayoutNode::leaf(2, 50.0, 20.0).with_margin(Edges {
        top: 4.0,
        right: 10.0,
        bottom: 6.0,
        left: 8.0,
    }));
    tree.insert(LayoutNode::leaf(3, 40.0, 30.0).with_margin(Edges::all(5.0)));
    tree.attach_child(1, 2);
    tree.attach_child(1, 3);

    tree.compute_layout(
        1,
        Constraints {
            max_width: 400.0,
            max_height: 200.0,
        },
    );
    let r1 = tree.rect(1).unwrap();
    let r2 = tree.rect(2).unwrap();
    let r3 = tree.rect(3).unwrap();
    assert_eq!((r2.x, r2.y, r2.width, r2.height), (8.0, 4.0, 50.0, 20.0));
    assert_eq!((r3.x, r3.y, r3.width, r3.height), (73.0, 5.0, 40.0, 30.0));
    assert_eq!((r1.width, r1.height), (118.0, 40.0));
}

#[test]
fn aspect_ratio_derives_missing_axis_for_both_width_and_height() {
    let mut tree = LayoutTree::new();
    let mut wide = LayoutNode::leaf(1, 0.0, 0.0).with_aspect_ratio(16.0 / 9.0);
    wide.width = Length::Px(320.0);
    tree.insert(wide);

    let tall = LayoutNode::leaf(2, 0.0, 100.0).with_aspect_ratio(0.5);
    tree.insert(tall);

    tree.compute_layout(
        1,
        Constraints {
            max_width: 800.0,
            max_height: 600.0,
        },
    );
    tree.compute_layout(
        2,
        Constraints {
            max_width: 800.0,
            max_height: 600.0,
        },
    );

    let r1 = tree.rect(1).unwrap();
    let r2 = tree.rect(2).unwrap();
    assert!((r1.width - 320.0).abs() < 1e-3);
    assert!((r1.height - 180.0).abs() < 1e-3);
    assert!((r2.width - 50.0).abs() < 1e-3);
    assert!((r2.height - 100.0).abs() < 1e-3);
}

#[test]
fn fill_width_inside_auto_column_in_row_does_not_inflate_to_window_width() {
    let mut tree = LayoutTree::new();
    let mut row = LayoutNode::flex(1, FlexDirection::Row, 10.0);
    row.width = Length::Fill;
    row.children = vec![2, 5];
    tree.insert(row);

    // Auto-width left column containing a 120px label + a fill_width divider.
    let mut col = LayoutNode::flex(2, FlexDirection::Column, 4.0);
    col.children = vec![3, 4];
    tree.insert(col);
    tree.insert(LayoutNode::leaf(3, 120.0, 20.0));
    let mut divider = LayoutNode::leaf(4, 0.0, 1.0);
    divider.width = Length::Fill;
    tree.insert(divider);

    // Right sibling must remain on-screen next to the 120px column.
    tree.insert(LayoutNode::leaf(5, 80.0, 40.0));

    tree.compute_layout(
        1,
        Constraints {
            max_width: 800.0,
            max_height: 600.0,
        },
    );
    let col_r = tree.rect(2).unwrap();
    let div_r = tree.rect(4).unwrap();
    let right_r = tree.rect(5).unwrap();
    assert_eq!(col_r.width, 120.0);
    assert_eq!(div_r.width, 120.0);
    assert_eq!(right_r.x, 130.0);
    assert_eq!(right_r.width, 80.0);
}
