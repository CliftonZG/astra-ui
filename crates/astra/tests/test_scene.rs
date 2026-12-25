use astra::prelude::*;
use astra::testing::TestScene;
use astra::text_input::TextInputEvent;

#[component]
fn preview_label() -> impl View {
    text("Preview").size(80., 20.)
}

#[test]
fn scene_can_scope_component_builders_without_losing_retained_frames() {
    let mut scene = TestScene::new(Constraints {
        max_width: 300.,
        max_height: 80.,
    });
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

#[test]
fn click_label_action_runs_the_on_click_closure() {
    use std::cell::RefCell;
    use std::rc::Rc;

    // A button whose on_click closure flips a flag. click_label alone must not run it
    // (the harness reports the action but never simulates the handler); click_label_action
    // resolves the action and invokes the registered closure, as astra-app does live.
    let fired = Rc::new(RefCell::new(0u32));
    let sink = Rc::clone(&fired);
    let mut scene = TestScene::new(Constraints {
        max_width: 200.,
        max_height: 60.,
    });

    let build = {
        let sink = Rc::clone(&sink);
        move || {
            let sink = Rc::clone(&sink);
            button("Go")
                .a11y_label("Go")
                .on_click(move || *sink.borrow_mut() += 1)
                .size(120., 40.)
        }
    };

    scene.render_with(build.clone());
    assert!(
        scene.click_label("Go").is_some(),
        "the button should be hittable"
    );
    assert_eq!(
        *fired.borrow(),
        0,
        "click_label must not run the on_click closure"
    );

    scene.render_with(build);
    assert!(
        scene.click_label_action("Go"),
        "a handler should be found and run"
    );
    assert_eq!(
        *fired.borrow(),
        1,
        "click_label_action runs the on_click closure exactly once"
    );
}

#[test]
fn single_line_field_submits_its_text_on_enter() {
    use astra::events::KeyMods;
    use std::cell::RefCell;
    use std::rc::Rc;

    // A single-line field with on_text_submit: pressing Enter must invoke the handler with the
    // field's current text. This is the pipeline a form/composer needs — app code can finally
    // read submitted input through the public run_app model.
    let submitted: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&submitted);
    let mut scene = TestScene::new(Constraints {
        max_width: 300.,
        max_height: 60.,
    });

    scene.render_with(move || {
        let sink = Rc::clone(&sink);
        text_field("Search")
            .field_id("q")
            .on_text_submit(move |value| sink.borrow_mut().push(value))
    });

    assert!(scene.focus_field("q"), "field should be focusable");
    assert!(
        scene.set_field_value("q", "ripgrep"),
        "field value should set"
    );

    let outcome = scene.dispatch(UiEvent::KeyDown {
        key: "Enter".into(),
        mods: KeyMods::default(),
    });
    assert!(
        outcome.handled,
        "Enter on the focused field should be handled"
    );
    assert_eq!(
        &*submitted.borrow(),
        &["ripgrep".to_string()],
        "submit delivers the current text"
    );
}
