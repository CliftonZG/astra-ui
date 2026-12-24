use astra_render::{DisplayList, FramePlan, LayerId, Rect, RenderTree};

#[test]
fn removing_a_visible_node_erases_old_pixels_and_invalidates_gpu_caches() {
    let mut tree = RenderTree::new();
    let viewport = Rect::new(0., 0., 200., 100.);
    let old = Rect::new(10., 10., 30., 20.);
    tree.insert_on_layer(7, LayerId::OVERLAY, old, None);
    tree.plan_and_rebuild(viewport, |_, _| DisplayList::new());
    assert!(tree.remove(7));
    assert!(!tree.remove(7));
    let (plan, stats) = tree.plan_and_rebuild(viewport, |_, _| panic!("removed node painted"));
    assert!(matches!(plan, FramePlan::OverlayPartial { .. }));
    assert_eq!(stats.damage_rect, Some(old));
    assert_eq!(tree.culled_nodes(), &[7]);
    assert_eq!(
        tree.plan_and_rebuild(viewport, |_, _| panic!()).0,
        FramePlan::NoOp
    );
}

#[test]
fn reordering_requires_an_exact_permutation_and_damages_changed_nodes() {
    let mut tree = RenderTree::new();
    let viewport = Rect::new(0., 0., 200., 100.);
    for id in [1, 2] {
        tree.insert(id, Rect::new(0., 0., 40., 30.), None);
    }
    tree.rebuild_dirty_only(|_, _| DisplayList::new());
    assert!(!tree.reorder(&[1, 1]));
    assert!(!tree.reorder(&[1]));
    assert!(!tree.reorder(&[1, 3]));
    assert!(tree.reorder(&[2, 1]));
    let mut painted = vec![];
    let (plan, _) = tree.plan_and_rebuild(viewport, |id, _| {
        painted.push(id);
        DisplayList::new()
    });
    assert_eq!(painted, [2, 1]);
    assert!(!matches!(plan, FramePlan::NoOp));
}
