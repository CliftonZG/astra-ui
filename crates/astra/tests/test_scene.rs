use astra::text_input::TextInputEvent;
use astra::prelude::*;
use astra::testing::TestScene;

#[component]
fn preview_label() -> impl View {
    text("Preview").size(80., 20.)
}

#[test]
fn scene_can_scope_component_builders_without_losing_retained_frames() {
    let mut scene = TestScene::new(Constraints { max_width: 300., max_height: 80. });
    scene.render_with(preview_label);
    let repeated = scene.render_with(preview_label);
    assert_eq!(repeated.profile.layouts_recomputed, 0);
    assert_eq!(repeated.profile.nodes_repainted, 0);
}

#[cfg(not(feature = "hot-reload"))]
#[test]
fn render_scope_has_no_storage_without_development_instrumentation() {
    assert_eq!(std::mem::size_of::<astra::host::RenderScope>(), 0);
}

#[test]
fn scene_snapshots_are_detached_and_retain_only_changed_work() {
    let mut scene = TestScene::new(Constraints {
        max_width: 300.,
        max_height: 80.,
    });
    let first = scene.render(text("first").size(40., 20.).on_click_id("open"));
    let changed = scene.render(text("second").size(80., 20.).on_click_id("save"));
    assert_eq!(first.hit_targets[0].rect.width, 40.);
    assert_eq!(first.semantics[0].label, "first");
    assert_eq!(changed.hit_targets[0].rect.width, 80.);
    assert_eq!(changed.semantics[0].label, "second");
    assert!(!changed.reconcile.remounted);
    assert_eq!(scene.click_action("open"), None);
    assert_eq!(
        scene.click_action("save").unwrap().action.as_deref(),
        Some("save")
    );
    let repeat = scene.render(text("second").size(80., 20.).on_click_id("save"));
    assert_eq!(repeat.profile.layouts_recomputed, 0);
    assert_eq!(repeat.profile.nodes_repainted, 0);
    assert_eq!(repeat.display_list, changed.display_list);
}

#[test]
fn scene_uses_the_real_text_input_path_and_named_state_survives_resize() {
    let mut scene = TestScene::new(Constraints {
        max_width: 300.,
        max_height: 80.,
    });
    let field = || text_field("Search").field_id("query").fill_width();
    scene.render(field());
    assert!(scene.host.focus_field("query"));
    scene.dispatch(UiEvent::Text(TextInputEvent::Insert("draft".into())));
    assert_eq!(scene.host.field_value("query"), Some("draft"));
    scene.resize(Constraints {
        max_width: 180.,
        max_height: 80.,
    });
    let frame = scene.render(field());
    assert_eq!(scene.host.field_value("query"), Some("draft"));
    assert_eq!(frame.hit_targets[0].rect.width, 180.);
    assert_eq!(frame.focused, Some(frame.hit_targets[0].id));
}
