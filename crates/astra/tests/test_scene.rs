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

#[test]
fn a_button_click_handler_can_read_a_field_value() {
    use std::cell::RefCell;
    use std::rc::Rc;

    // A Send button whose on_click reads the composer field via current_field_value — the path a
    // click handler needs because it has no reference to the host. The host publishes field values
    // each frame; the handler reads the snapshot.
    let sent: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&sent);
    let mut scene = TestScene::new(Constraints {
        max_width: 400.,
        max_height: 120.,
    });

    let build = move || {
        let sink = Rc::clone(&sink);
        col![8.0;
            text_field("Message").field_id("composer"),
            button("Send").a11y_label("Send").on_click(move || {
                if let Some(text) = astra::widgets::current_field_value("composer") {
                    sink.borrow_mut().push(text);
                }
            }),
        ]
    };

    scene.render_with(build.clone());
    assert!(scene.set_field_value("composer", "hi there"), "field set");
    // A frame must publish the new value before the click reads it.
    scene.render_with(build);
    assert!(scene.click_label_action("Send"), "Send handler runs");
    assert_eq!(
        &*sent.borrow(),
        &["hi there".to_string()],
        "button read the live field value"
    );
}

#[test]
fn a_handler_can_clear_a_field_via_request_set_field_value() {
    // The symmetric write path: a Send handler clears the composer after reading it. The host
    // applies the queued write at the start of the next frame.
    let mut scene = TestScene::new(Constraints {
        max_width: 400.,
        max_height: 120.,
    });
    let build = || {
        col![8.0;
            text_field("Message").field_id("composer"),
            button("Send").a11y_label("Send").on_click(|| {
                let _ = astra::widgets::current_field_value("composer");
                astra::widgets::request_set_field_value("composer", "");
            }),
        ]
    };
    scene.render_with(build);
    scene.set_field_value("composer", "draft text");
    scene.render_with(build);
    assert_eq!(scene.field_value("composer").as_deref(), Some("draft text"));
    assert!(scene.click_label_action("Send"));
    // click_label_action refreshes once; the queued write applies at that frame's start.
    scene.render_with(build);
    assert_eq!(
        scene.field_value("composer").as_deref(),
        Some(""),
        "composer cleared after send"
    );
}

#[test]
fn a_requested_scroll_offset_is_applied_and_clamped_to_the_content() {
    let mut scene = TestScene::new(Constraints {
        max_width: 100.,
        max_height: 100.,
    });
    let build = || {
        scroll_view(100., 100., 500.)
            .push(text("row"))
            .scroll_id("log")
    };
    scene.render_with(build);
    astra::widgets::request_scroll_offset("log", 0., f32::MAX);
    scene.render_with(build);
    assert_eq!(scene.host.app().scroll_offset("log").1, 400.);
}

fn rows(count: usize) -> VStack {
    (0..count).fold(VStack::new(0.), |col, i| {
        col.push(
            box_view()
                .width(80.)
                .height(30.)
                .a11y_label(format!("row {i}")),
        )
    })
}

#[test]
fn a_scroll_view_reaches_its_last_child_when_the_declared_extent_is_too_small() {
    let mut scene = TestScene::new(Constraints {
        max_width: 100.,
        max_height: 100.,
    });
    // Ten 30px rows plus 10px padding top and bottom = 320px of content; 0.0 is declared.
    let build = || {
        scroll_view(100., 100., 0.)
            .push(rows(10).pad(10.))
            .scroll_id("auto")
    };
    scene.render_with(build);
    astra::widgets::request_scroll_offset("auto", 0., f32::MAX);
    scene.render_with(build);
    assert_eq!(scene.host.app().scroll_offset("auto").1, 220.);
}

#[test]
fn a_scroll_to_the_end_follows_content_that_grew_in_the_same_frame() {
    let mut scene = TestScene::new(Constraints {
        max_width: 100.,
        max_height: 100.,
    });
    scene.render(scroll_view(100., 100., 0.).push(rows(4)).scroll_id("log"));
    // The frame that adds two rows also asks for the end: it must land on the new end (180 - 100).
    astra::widgets::request_scroll_offset("log", 0., f32::MAX);
    scene.render(scroll_view(100., 100., 0.).push(rows(6)).scroll_id("log"));
    assert_eq!(scene.host.app().scroll_offset("log").1, 80.);
}

#[test]
fn a_larger_declared_extent_still_wins_over_the_measured_one() {
    let mut scene = TestScene::new(Constraints {
        max_width: 100.,
        max_height: 100.,
    });
    let build = || scroll_view(100., 100., 500.).push(rows(2)).scroll_id("big");
    scene.render_with(build);
    astra::widgets::request_scroll_offset("big", 0., f32::MAX);
    scene.render_with(build);
    assert_eq!(scene.host.app().scroll_offset("big").1, 400.);
}

#[test]
fn a_hover_background_paints_only_while_the_pointer_is_over_the_row() {
    use astra::events::UiEvent;
    use astra_render::DrawCommand;
    let hover = [0.2, 0.4, 0.6, 1.0];
    let build = || {
        box_view()
            .width(80.)
            .height(30.)
            .background([0.1, 0.1, 0.1, 1.0])
            .hover_background(hover)
            .a11y_label("row")
            .on_click(|| {})
    };
    let painted = |frame: &astra::testing::SceneSnapshot| {
        frame.display_list.commands.iter().any(|c| {
            matches!(c, DrawCommand::RoundedRect { color, .. }
                if (color.r - 0.2).abs() < 1e-3 && (color.b - 0.6).abs() < 1e-3)
        })
    };
    let mut scene = TestScene::new(Constraints {
        max_width: 100.,
        max_height: 100.,
    });
    assert!(!painted(&scene.render_with(build)));
    scene.dispatch(UiEvent::PointerMove { x: 10., y: 10. });
    assert!(painted(&scene.render_with(build)));
    scene.dispatch(UiEvent::PointerMove { x: 95., y: 95. });
    assert!(!painted(&scene.render_with(build)));
}

#[test]
fn a_decorative_hover_child_does_not_swallow_its_interactive_ancestor_click() {
    use astra::events::UiEvent;
    use astra_render::DrawCommand;
    use std::cell::Cell;
    use std::rc::Rc;

    // The idiomatic nested pattern: an interactive parent (a11y_label + on_click) wrapping a
    // purely decorative hover-styled child that covers the parent's center. A center click must
    // resolve the PARENT's action even though the child paints on top, and the child's hover
    // highlight must still appear under the pointer. Regression guard for the hover hit-target
    // change that briefly let a decorative child with no action swallow the ancestor's click.
    let hover = [0.2, 0.4, 0.6, 1.0];
    let fired = Rc::new(Cell::new(0u32));
    let sink = Rc::clone(&fired);
    let build = move || {
        let sink = Rc::clone(&sink);
        VStack::new(0.)
            .push(
                // Decorative tile: hover_background but NO on_click / role / cursor / focus.
                box_view()
                    .width(80.)
                    .height(40.)
                    .background([0.1, 0.1, 0.1, 1.0])
                    .hover_background(hover),
            )
            .width(80.)
            .a11y_label("Chat")
            .role(SemanticsRoleTag::Button)
            .on_click(move || sink.set(sink.get() + 1))
    };
    let painted = |frame: &astra::testing::SceneSnapshot| {
        frame.display_list.commands.iter().any(|c| {
            matches!(c, DrawCommand::RoundedRect { color, .. }
                if (color.r - 0.2).abs() < 1e-3 && (color.b - 0.6).abs() < 1e-3)
        })
    };
    let mut scene = TestScene::new(Constraints {
        max_width: 80.,
        max_height: 40.,
    });
    scene.render_with(build.clone());

    // A center click resolves the parent's action, not the decorative child's (which has none).
    assert!(
        scene.click_label_action("Chat"),
        "the interactive ancestor's on_click must run on a center click"
    );
    assert_eq!(fired.get(), 1, "the parent handler ran exactly once");

    // The decorative child still highlights on hover (hover hit-targeting preserved).
    assert!(
        !painted(&scene.render_with(build.clone())),
        "no hover highlight before the pointer arrives"
    );
    scene.dispatch(UiEvent::PointerMove { x: 40., y: 20. });
    assert!(
        painted(&scene.render_with(build)),
        "the decorative child paints its hover_background under the pointer"
    );
}

#[test]
fn a_right_click_runs_the_on_right_click_handler_without_moving_focus() {
    use std::cell::Cell;
    use std::rc::Rc;
    let menu = Rc::new(Cell::new(0));
    let opened = Rc::clone(&menu);
    let left = Rc::new(Cell::new(0));
    let clicked = Rc::clone(&left);
    let mut scene = TestScene::new(Constraints {
        max_width: 200.,
        max_height: 60.,
    });
    let build = move || {
        let opened = Rc::clone(&opened);
        let clicked = Rc::clone(&clicked);
        box_view()
            .width(160.)
            .height(40.)
            .a11y_label("Chat row")
            .role(SemanticsRoleTag::ListItem)
            .on_click(move || clicked.set(clicked.get() + 1))
            .on_right_click(move || opened.set(opened.get() + 1))
    };
    scene.render_with(build);
    assert!(
        scene.right_click_label_action("Chat row"),
        "right-click should resolve a handler"
    );
    assert_eq!(menu.get(), 1, "the context-menu handler ran");
    assert_eq!(left.get(), 0, "a right-click never fires the left on_click");
}
