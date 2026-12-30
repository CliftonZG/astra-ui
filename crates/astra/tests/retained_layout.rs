//! A retained edit must produce the same observable frame as a fresh mount.
use astra::host::DeclarativeHost;
use astra::prelude::*;
use astra::widgets::{ViewModifier, ViewNode};
use astra_widgets::ScrollPhase;

#[derive(Clone)]
struct Tree(ViewNode);

impl View for Tree {
    fn into_node(self, _: &mut u64) -> ViewNode {
        self.0
    }
}

fn tree() -> Tree {
    let mut next = 1;
    Tree(
        hstack(5.)
            .push(text("a").size(40., 20.).on_click_id("a"))
            .push(text("b").size(30., 20.).on_click_id("b"))
            .size(300., 80.)
            .into_node(&mut next),
    )
}

fn bounds() -> Constraints {
    Constraints {
        max_width: 300.,
        max_height: 80.,
    }
}

fn assert_frame_matches(retained: &DeclarativeHost, fresh: &DeclarativeHost) {
    assert_eq!(retained.hit_targets.targets(), fresh.hit_targets.targets());
    assert_eq!(retained.display_list(), fresh.display_list());
    for id in 1..=3 {
        assert_eq!(retained.layout.rect(id), fresh.layout.rect(id), "node {id}");
    }
}

#[test]
fn layout_edits_and_removals_match_fresh_mount_without_remounting() {
    let changes: &[fn(&mut ViewNode)] = &[
        |n| n.children[0].modifiers.width = Some(100.),
        |n| n.children[0].modifiers.height = Some(45.),
        |n| n.spacing = 20.,
        |n| n.modifiers.padding_edges = Some([5., 15., 10., 20.]),
        |n| n.children[0].modifiers.min_size = Some([80., 35.]),
        |n| n.children[0].modifiers.max_size = Some([20., 10.]),
        |n| n.children[0].modifiers.width_fill = true,
        |n| n.children[0].modifiers.height_fill = true,
        |n| n.children[0].modifiers.flex_grow = Some(1.),
        |n| n.children[0].modifiers.flex_basis = Some(80.),
        |n| n.children[0].modifiers.margin = Some([2., 3., 4., 5.]),
        |n| n.modifiers.align_items = Some(CrossAlign::Center),
        |n| n.modifiers.justify_content = Some(MainJustify::End),
        |n| {
            n.modifiers.width = Some(50.);
            n.modifiers.flex_wrap = true;
        },
        |n| {
            n.children[0].modifiers.height = None;
            n.children[0].modifiers.aspect_ratio = Some(2.);
        },
    ];
    for (case, change) in changes.iter().enumerate() {
        let initial = tree();
        let mut edited = initial.clone();
        change(&mut edited.0);
        let mut retained = DeclarativeHost::default();
        retained.mount(initial.clone(), bounds());
        for next in [edited, initial] {
            retained.reconcile(next.clone(), bounds());
            assert!(!retained.last_reconcile_stats().remounted, "case {case}");
            let mut fresh = DeclarativeHost::default();
            fresh.mount(next.clone(), bounds());
            assert_frame_matches(&retained, &fresh);
            let repeat = retained.reconcile(next, bounds());
            assert_eq!(repeat.layouts_recomputed, 0, "repeat case {case}");
            assert_eq!(repeat.nodes_repainted, 0, "repeat case {case}");
        }
    }
}

#[test]
fn paint_only_edits_do_not_run_layout() {
    let mut retained = DeclarativeHost::default();
    retained.mount(tree(), bounds());
    let mut colored = tree();
    colored.0.children[0].modifiers.foreground = Some([1., 0., 0., 1.]);
    let frame = retained.reconcile(colored.clone(), bounds());
    assert_eq!(frame.layouts_recomputed, 0);
    let mut fresh = DeclarativeHost::default();
    fresh.mount(colored, bounds());
    assert_frame_matches(&retained, &fresh);
}

#[test]
fn action_edits_update_hit_testing_even_when_bounds_are_unchanged() {
    let mut host = DeclarativeHost::default();
    host.mount(tree(), bounds());
    let mut edited = tree();
    edited.0.children[0].modifiers.on_click = Some("new-action".into());
    host.reconcile(edited, bounds());
    assert_eq!(host.pointer_click(10., 10.).as_deref(), Some("new-action"));
}

#[test]
fn layout_modifier_defaults_can_be_restored() {
    let mut edited = tree();
    edited.0.children[0].modifiers = ViewModifier::default();
    let mut host = DeclarativeHost::default();
    host.mount(tree(), bounds());
    host.reconcile(edited.clone(), bounds());
    let mut fresh = DeclarativeHost::default();
    fresh.mount(edited, bounds());
    assert_frame_matches(&host, &fresh);
}

#[test]
fn clipping_changes_update_hits_without_changing_layout() {
    let mut initial = tree();
    initial.0.modifiers.clip = false;
    initial.0.modifiers.width = Some(50.);
    let mut host = DeclarativeHost::default();
    host.mount(initial.clone(), bounds());
    assert!(host.hit_targets.targets()[1].rect.width > 5.);
    initial.0.modifiers.clip = true;
    let frame = host.reconcile(initial.clone(), bounds());
    assert_eq!(frame.layouts_recomputed, 0);
    let mut fresh = DeclarativeHost::default();
    fresh.mount(initial, bounds());
    assert_frame_matches(&host, &fresh);
}

#[test]
fn changing_scroll_extents_clamps_the_retained_offset() {
    let view = |extent| {
        ScrollView::vertical(100., 80., extent)
            .scroll_id("list")
            .push(text("content").size(100., extent))
    };
    let mut host = DeclarativeHost::default();
    host.mount(view(300.), bounds());
    assert!(host.handle_scroll(10., 10., 0., 120., ScrollPhase::Moved));
    host.reconcile(view(100.), bounds());
    assert!(!host.last_reconcile_stats().remounted);
    assert_eq!(host.scroll_state("list").unwrap().offset_y, 20.);
    host.reconcile(view(300.), bounds());
    assert!(host.handle_scroll(10., 10., 0., 50., ScrollPhase::Moved));
    assert_eq!(host.scroll_state("list").unwrap().offset_y, 70.);
}
