use astra_style_layout::{Constraints, FlexDirection, LayoutNode, LayoutTree, Length};

fn bounds() -> Constraints {
    Constraints {
        max_width: 300.,
        max_height: 80.,
    }
}

#[test]
fn replacing_layout_inputs_preserves_children_and_repositions_cached_siblings() {
    let mut tree = LayoutTree::new();
    tree.insert(LayoutNode::flex(1, FlexDirection::Row, 5.));
    tree.insert(LayoutNode::leaf(2, 40., 20.));
    tree.insert(LayoutNode::leaf(3, 30., 20.));
    tree.attach_child(1, 2);
    tree.attach_child(1, 3);
    tree.compute_layout(1, bounds());
    assert_eq!(tree.rect(3).unwrap().x, 45.);
    assert!(tree.update(LayoutNode::flex(1, FlexDirection::Row, 20.)));
    tree.compute_layout(1, bounds());
    assert_eq!(tree.rect(3).unwrap().x, 60.);
    assert_eq!(tree.compute_layout(1, bounds()).recomputed, 0);
    assert!(!tree.update(LayoutNode::leaf(99, 10., 10.)));
}

#[test]
fn resizing_a_fixed_boundary_also_invalidates_its_parent() {
    let mut tree = LayoutTree::new();
    tree.insert(LayoutNode::flex(1, FlexDirection::Row, 5.));
    let fixed = |width| {
        let mut node = LayoutNode::leaf(2, 0., 0.);
        node.width = Length::Px(width);
        node.height = Length::Px(20.);
        node
    };
    tree.insert(fixed(40.));
    tree.insert(LayoutNode::leaf(3, 30., 20.));
    tree.attach_child(1, 2);
    tree.attach_child(1, 3);
    tree.compute_layout(1, bounds());
    assert!(tree.update(fixed(100.)));
    tree.compute_layout(1, bounds());
    assert_eq!(tree.rect(3).unwrap().x, 105.);
}

#[test]
fn moving_a_clean_subtree_translates_descendants_without_recomputing_layout() {
    let mut tree = LayoutTree::new();
    tree.insert(LayoutNode::flex(1, FlexDirection::Row, 5.));
    tree.insert(LayoutNode::leaf(2, 40., 20.));
    tree.insert(LayoutNode::flex(3, FlexDirection::Column, 0.));
    tree.insert(LayoutNode::leaf(4, 30., 20.));
    tree.attach_child(1, 2);
    tree.attach_child(1, 3);
    tree.attach_child(3, 4);
    tree.compute_layout(1, bounds());
    assert_eq!(tree.rect(4).unwrap().x, 45.);
    tree.set_intrinsic_size(2, 100., 20.);
    let stats = tree.compute_layout(1, bounds());
    assert_eq!(tree.rect(3).unwrap().x, 105.);
    assert_eq!(tree.rect(4).unwrap().x, 105.);
    assert_eq!(stats.recomputed, 2);
    assert_eq!(stats.cached, 1);
}

#[test]
fn removing_and_reordering_children_updates_topology_without_losing_survivors() {
    let mut tree = LayoutTree::new();
    tree.insert(LayoutNode::flex(1, FlexDirection::Row, 5.));
    for id in [2, 3, 4] {
        tree.insert(LayoutNode::leaf(id, 40., 20.));
        tree.attach_child(1, id);
    }
    tree.compute_layout(1, bounds());
    assert!(tree.remove(3));
    assert!(!tree.remove(3));
    assert!(!tree.reorder_children(1, &[2, 2]));
    assert!(tree.reorder_children(1, &[4, 2]));
    tree.compute_layout(1, bounds());
    assert!(tree.rect(3).is_none());
    assert_eq!(tree.rect(4).unwrap().x, 0.);
    assert_eq!(tree.rect(2).unwrap().x, 45.);
    assert_eq!(tree.compute_layout(1, bounds()).recomputed, 0);
}
