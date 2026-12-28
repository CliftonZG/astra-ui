use super::*;
use astra_render::Rect;
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn view_that_fits_selects_first_fitting_and_falls_back_to_last() {
    let sizes = [(400.0, 120.0), (240.0, 80.0), (100.0, 40.0)];

    assert_eq!(
        select_fitting_index(
            Constraints {
                max_width: 500.0,
                max_height: 200.0
            },
            &sizes
        ),
        0
    );
    assert_eq!(
        select_fitting_index(
            Constraints {
                max_width: 300.0,
                max_height: 100.0
            },
            &sizes
        ),
        1
    );
    // None fit -> falls back to last candidate.
    assert_eq!(
        select_fitting_index(
            Constraints {
                max_width: 50.0,
                max_height: 20.0
            },
            &sizes
        ),
        2
    );
    assert_eq!(
        select_fitting_index(
            Constraints {
                max_width: 500.0,
                max_height: 500.0
            },
            &[]
        ),
        0
    );
}

#[test]
fn view_that_fits_invokes_only_selected_builder_and_handles_empty() {
    let empty = view_that_fits(
        Constraints {
            max_width: 300.0,
            max_height: 300.0,
        },
        Vec::new(),
    );
    assert!(empty.is_none());

    let called_wide = Rc::new(Cell::new(false));
    let called_compact = Rc::new(Cell::new(false));
    let cw = Rc::clone(&called_wide);
    let cc = Rc::clone(&called_compact);

    let chosen = view_that_fits(
        Constraints {
            max_width: 220.0,
            max_height: 100.0,
        },
        vec![
            (
                400.0,
                80.0,
                Box::new(move || {
                    cw.set(true);
                    let mut id = 1;
                    text("wide").into_node(&mut id)
                }),
            ),
            (
                180.0,
                60.0,
                Box::new(move || {
                    cc.set(true);
                    let mut id = 1;
                    text("compact").into_node(&mut id)
                }),
            ),
        ],
    )
    .expect("should select compact candidate");

    assert!(!called_wide.get());
    assert!(called_compact.get());
    assert_eq!(chosen.label.as_deref(), Some("compact"));

    // Also exercise FitCandidate<V> generic helper.
    let picked = view_that_fits_candidates(
        Constraints {
            max_width: 150.0,
            max_height: 100.0,
        },
        vec![
            FitCandidate::new(300.0, 50.0, || "large"),
            FitCandidate::new(120.0, 50.0, || "small"),
        ],
    );
    assert_eq!(picked, Some("small"));
}

struct MaxHeightKey;
impl PreferenceKey for MaxHeightKey {
    type Value = f32;
    fn default_value() -> Self::Value {
        0.0
    }
    fn reduce(value: &mut Self::Value, next: Self::Value) {
        *value = value.max(next);
    }
}

#[test]
fn preference_key_child_to_parent_reduction_and_nested_isolation() {
    // Direct collector usage.
    let mut direct = PreferenceCollector::<MaxHeightKey>::new();
    direct.emit(24.0);
    direct.emit(48.0);
    direct.emit(32.0);
    assert_eq!(direct.value(), 48.0);

    // Thread-local child -> parent propagation with nested scope isolation.
    assert!(!PreferenceCollector::<MaxHeightKey>::emit_current(99.0));
    let (inner_out, parent_max) = PreferenceCollector::<MaxHeightKey>::with_collector(|| {
        assert!(PreferenceCollector::<MaxHeightKey>::emit_current(30.0));
        let (_, child_max) = PreferenceCollector::<MaxHeightKey>::with_collector(|| {
            assert!(PreferenceCollector::<MaxHeightKey>::emit_current(120.0));
            assert!(PreferenceCollector::<MaxHeightKey>::emit_current(80.0));
        });
        assert_eq!(child_max, 120.0);
        assert!(PreferenceCollector::<MaxHeightKey>::emit_current(55.0));
        child_max
    });
    assert_eq!(inner_out, 120.0);
    assert_eq!(parent_max, 55.0);
    assert!(!PreferenceCollector::<MaxHeightKey>::emit_current(10.0));
}

#[test]
fn preference_collector_cleans_up_on_panic() {
    let res = std::panic::catch_unwind(|| {
        let _ = PreferenceCollector::<MaxHeightKey>::with_collector(|| {
            PreferenceCollector::<MaxHeightKey>::emit_current(42.0);
            panic!("simulated child panic");
        });
    });
    assert!(res.is_err());
    assert!(!PreferenceCollector::<MaxHeightKey>::emit_current(7.0));
}

#[test]
fn safe_area_inset_and_ignores_safe_area_apply_expected_padding() {
    let insets = [44.0, 12.0, 34.0, 12.0];

    let mut next_id = 1;
    let inset_node = safe_area_inset(
        insets,
        SafeAreaEdges::vertical(),
        text("tab bar"),
        text("body"),
    )
    .into_node(&mut next_id);
    assert_eq!(
        inset_node.modifiers.padding_edges,
        Some([44.0, 0.0, 34.0, 0.0])
    );

    let mut next_id = 1;
    let ignored_top = ignores_safe_area(
        insets,
        SafeAreaEdges {
            top: true,
            right: false,
            bottom: false,
            left: false,
        },
        text("hero"),
    )
    .into_node(&mut next_id);
    assert_eq!(
        ignored_top.modifiers.padding_edges,
        Some([0.0, 12.0, 34.0, 12.0])
    );

    let mut next_id = 1;
    let ignored_all =
        ignores_safe_area(insets, SafeAreaEdges::all(), text("edge-to-edge"))
            .into_node(&mut next_id);
    assert_eq!(
        ignored_all.modifiers.padding_edges,
        Some([0.0, 0.0, 0.0, 0.0])
    );
}

#[test]
fn radial_layout_places_items_equidistant_from_center() {
    let layout = RadialLayout {
        radius: Some(100.0),
        start_angle_rad: 0.0,
    };
    let items = [(20.0, 20.0); 4];
    let size = layout.size_that_fits(
        Constraints {
            max_width: 400.0,
            max_height: 400.0,
        },
        &items,
    );
    assert_eq!(size, (220.0, 220.0));

    let bounds = Rect::new(0.0, 0.0, 300.0, 300.0);
    let positions = layout.place_subviews(bounds, &items);
    assert_eq!(positions.len(), 4);

    // Item 0 at angle 0 (3 o'clock): center (250, 150) -> top-left (240, 140)
    assert!((positions[0].0 - 240.0).abs() < 1e-3);
    assert!((positions[0].1 - 140.0).abs() < 1e-3);
    // Item 2 at angle PI (9 o'clock): center (50, 150) -> top-left (40, 140)
    assert!((positions[2].0 - 40.0).abs() < 1e-3);
    assert!((positions[2].1 - 140.0).abs() < 1e-3);
}

#[test]
fn masonry_layout_packs_shortest_column_and_measures_height() {
    let layout = MasonryLayout {
        columns: 2,
        spacing: 10.0,
    };
    // Item heights: col0 gets 100, col1 gets 40, then col1 (40 < 100) gets 50 -> col1=100,
    // then col0 (tie -> col0) gets 30 -> col0=140.
    let items = [(100.0, 100.0), (100.0, 40.0), (100.0, 50.0), (100.0, 30.0)];
    let size = layout.size_that_fits(
        Constraints {
            max_width: 210.0,
            max_height: 1000.0,
        },
        &items,
    );
    assert_eq!(size, (210.0, 140.0));

    let bounds = Rect::new(10.0, 20.0, 210.0, 140.0);
    let pos = layout.place_subviews(bounds, &items);
    assert_eq!(
        pos,
        vec![
            (10.0, 20.0),   // col 0, y=0
            (120.0, 20.0),  // col 1, y=0
            (120.0, 70.0),  // col 1, y=40+10
            (10.0, 130.0),  // col 0, y=100+10
        ]
    );
}

#[test]
fn container_relative_frame_sets_proportional_dimensions() {
    let mut next_id = 1;
    let node =
        container_relative_frame((800.0, 600.0), Some(0.5), Some(0.25), text("card"))
            .into_node(&mut next_id);
    assert_eq!(node.modifiers.width, Some(400.0));
    assert_eq!(node.modifiers.height, Some(150.0));

    let mut next_id = 1;
    let width_only =
        container_relative_frame((500.0, 400.0), Some(0.8), None, text("banner"))
            .into_node(&mut next_id);
    assert_eq!(width_only.modifiers.width, Some(400.0));
    assert_eq!(width_only.modifiers.height, None);
}
