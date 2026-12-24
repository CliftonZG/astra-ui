use astra::prelude::*;
use astra::testing::TestScene;
use astra::text_input::TextInputEvent;
use astra_platform::{Locale, ResourceKey, StringCatalog};
use astra_widgets::ScrollPhase;

fn bounds() -> Constraints {
    Constraints {
        max_width: 400.,
        max_height: 300.,
    }
}

fn rows(keys: &[&str]) -> impl View {
    let mut list = vstack(4.);
    for key in keys {
        list = list.push(text_field(*key).key(*key).size(150., 30.).on_click_id(*key));
    }
    list
}

fn id(scene: &TestScene, action: &str) -> u64 {
    scene.host.hit_targets.target_by_action(action).unwrap().id
}

#[test]
fn keyed_insert_reorder_and_delete_preserve_draft_selection_focus_and_preedit() {
    let mut scene = TestScene::new(bounds());
    scene.render(rows(&["a", "b"]));
    let b = id(&scene, "b");
    scene.host.hit_targets.set_focus(Some(b));
    scene.dispatch(UiEvent::Text(TextInputEvent::Insert("draft".into())));
    for event in [
        TextInputEvent::MoveDocStart { extend: false },
        TextInputEvent::MoveRight { extend: false },
        TextInputEvent::MoveRight { extend: true },
        TextInputEvent::MoveRight { extend: true },
        TextInputEvent::ImePreedit(Some("候補".into())),
    ] {
        scene.dispatch(UiEvent::Text(event));
    }
    let frame = scene.render(rows(&["c", "b", "a"]));
    assert!(!frame.reconcile.remounted);
    assert_eq!(id(&scene, "b"), b);
    assert_eq!(frame.focused, Some(b));
    let state = &scene.host.text_states[&b];
    assert_eq!(state.text, "draft");
    assert_eq!(state.selected_text(), Some("ra"));
    assert_eq!(state.ime_preedit.as_deref(), Some("候補"));
    assert_eq!(scene.host.text_field_value(id(&scene, "c")), Some(""));
    scene.render(rows(&["b"]));
    assert_eq!(id(&scene, "b"), b);
    assert_eq!(scene.host.text_field_value(b), Some("draft"));
    assert_eq!(scene.host.text_states.len(), 1);
    let repeat = scene.render(rows(&["b"]));
    assert_eq!(repeat.profile.layouts_recomputed, 0);
    assert_eq!(repeat.profile.nodes_repainted, 0);
    scene.dispatch(UiEvent::Text(TextInputEvent::Undo));
    assert_eq!(scene.host.text_field_value(b), Some(""));
}

#[test]
fn removed_controls_release_focus_bindings_and_state_without_reusing_ids() {
    let mut scene = TestScene::new(bounds());
    scene.render(rows(&["a", "b"]));
    let b = id(&scene, "b");
    scene.click_action("b");
    scene.dispatch(UiEvent::Text(TextInputEvent::Insert(
        "private draft".into(),
    )));
    scene
        .host
        .reactive_bindings
        .bind_label(b, || "bound".into());
    scene.render(rows(&["a"]));
    assert_eq!(scene.host.hit_targets.focused_id(), None);
    assert!(!scene.host.text_states.contains_key(&b));
    assert!(scene.host.layout.rect(b).is_none());
    assert!(scene.host.styles.computed(b).is_none());
    assert!(scene.host.semantics.get(b).is_none());
    assert!(scene.host.reactive_bindings.is_empty());
    scene.render(rows(&["a", "b"]));
    assert_ne!(id(&scene, "b"), b);
    assert_eq!(scene.host.text_field_value(id(&scene, "b")), Some(""));
}

#[test]
fn keys_are_scoped_to_the_parent_and_control_kind() {
    let parent = |name: &str, replacement: bool| {
        let mut node = vstack(0.);
        if replacement {
            node = node.push(text("replacement").key("shared").on_click_id(name));
        } else {
            node = node.push(text_field("draft").key("shared").on_click_id(name));
        }
        node.key(name)
    };
    let mut scene = TestScene::new(bounds());
    scene.render(
        vstack(0.)
            .push(parent("left", false))
            .push(parent("right", false)),
    );
    let left = id(&scene, "left");
    let right = id(&scene, "right");
    assert_ne!(left, right);
    scene.host.text_states.get_mut(&left).unwrap().text = "left draft".into();
    scene.host.text_states.get_mut(&right).unwrap().text = "right draft".into();
    scene.render(
        vstack(0.)
            .push(parent("right", false))
            .push(parent("left", true)),
    );
    assert_eq!(id(&scene, "right"), right);
    assert_eq!(scene.host.text_field_value(right), Some("right draft"));
    assert_ne!(id(&scene, "left"), left);
    assert!(!scene.host.text_states.contains_key(&left));
}

#[test]
fn duplicate_sibling_keys_are_rejected_before_mutating_the_working_view() {
    let mut scene = TestScene::new(bounds());
    let before = scene.render(rows(&["a", "b"]));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        scene.render(rows(&["a", "a"]));
    }));
    assert!(result.is_err());
    let after = scene.render(rows(&["a", "b"]));
    assert_eq!(after.hit_targets, before.hit_targets);
    assert_eq!(after.display_list, before.display_list);
    assert!(!after.reconcile.remounted);
}

#[test]
fn keyed_z_order_and_insertion_match_a_fresh_mount() {
    let view = |keys: &[&str]| {
        let mut stack = zstack();
        for key in keys {
            stack = stack.push(text(*key).key(*key).on_click_id(*key).size(80., 30.));
        }
        stack
    };
    let mut retained = TestScene::new(bounds());
    retained.render(view(&["a", "b"]));
    let frame = retained.render(view(&["b", "c", "a"]));
    assert!(!frame.reconcile.remounted);
    let mut fresh = TestScene::new(bounds());
    let expected = fresh.render(view(&["b", "c", "a"]));
    assert_eq!(frame.display_list, expected.display_list);
    assert_eq!(retained.host.pointer_click(10., 10.).as_deref(), Some("a"));
}

#[test]
fn moving_a_key_to_another_parent_starts_a_new_control_lifetime() {
    let view = |on_left| {
        let mut left = vstack(0.);
        let mut right = vstack(0.);
        if on_left {
            left = left.push(text_field("draft").key("field").on_click_id("field"));
        } else {
            right = right.push(text_field("draft").key("field").on_click_id("field"));
        }
        hstack(5.).push(left.key("left")).push(right.key("right"))
    };
    let mut scene = TestScene::new(bounds());
    scene.render(view(true));
    let previous = id(&scene, "field");
    scene.host.text_states.get_mut(&previous).unwrap().text = "left only".into();
    scene.render(view(false));
    let next = id(&scene, "field");
    assert_ne!(previous, next);
    assert_eq!(scene.host.text_field_value(next), Some(""));
    assert!(!scene.host.text_states.contains_key(&previous));
}

#[test]
fn named_fields_cannot_override_key_and_kind_lifetime_boundaries() {
    let mut scene = TestScene::new(bounds());
    scene.render(text_field("single").key("draft").field_id("editor"));
    scene.host.set_field_value("editor", "single-line draft");
    scene.host.focus_field("editor");
    let previous = scene.host.hit_targets.focused_id().unwrap();
    scene.render(
        TextEditor::new("multi", 150., 80.)
            .key("draft")
            .field_id("editor"),
    );
    assert_eq!(scene.host.field_value("editor"), Some(""));
    assert_eq!(scene.host.hit_targets.focused_id(), None);
    assert!(!scene.host.text_states.contains_key(&previous));
}

#[test]
fn deleting_an_active_drag_does_not_select_text_in_a_different_row() {
    let mut scene = TestScene::new(bounds());
    scene.render(rows(&["a", "b"]));
    let b = scene.host.hit_targets.target_by_action("b").unwrap().rect;
    scene.dispatch(UiEvent::PointerDown {
        x: b.x + 5.,
        y: b.y + 5.,
    });
    scene.render(rows(&["a"]));
    let a = id(&scene, "a");
    scene.host.text_states.get_mut(&a).unwrap().text = "not selected".into();
    scene.dispatch(UiEvent::PointerMove { x: 100., y: 5. });
    assert_eq!(scene.host.text_states[&a].selected_range(), None);
    assert_eq!(scene.host.hit_targets.focused_id(), None);
}

#[test]
fn repeated_row_churn_keeps_state_and_retained_tree_sizes_bounded() {
    let mut scene = TestScene::new(bounds());
    scene.render(rows(&["stable", "first"]));
    let stable = id(&scene, "stable");
    for index in 0..50 {
        let key = format!("temporary-{index}");
        let frame = scene.render(rows(&[&key, "stable"]));
        assert!(!frame.reconcile.remounted);
        assert_eq!(id(&scene, "stable"), stable);
        assert_eq!(scene.host.text_states.len(), 2);
        assert_eq!(scene.host.widgets.node_count(), 3);
        assert_eq!(scene.host.semantics.len(), 3);
        assert_eq!(scene.host.reactive_bindings.len(), 0);
        assert_eq!(
            frame.profile.nodes_repainted + frame.profile.nodes_reused,
            3
        );
    }
}

#[test]
fn inserting_rows_keeps_an_unaffected_toolbar_cached() {
    let view = |keys: &[&str]| {
        vstack(0.)
            .push(
                text("Toolbar")
                    .key("toolbar")
                    .size(200., 30.)
                    .on_click_id("toolbar"),
            )
            .push(rows(keys).key("list"))
    };
    let mut scene = TestScene::new(bounds());
    scene.render(view(&["a", "b"]));
    let toolbar = id(&scene, "toolbar");
    let frame = scene.render(view(&["c", "a", "b"]));
    assert_eq!(id(&scene, "toolbar"), toolbar);
    assert!(!frame.reconcile.remounted);
    assert!(frame.profile.nodes_reused >= 1);
    let repeat = scene.render(view(&["c", "a", "b"]));
    assert_eq!(repeat.profile.nodes_repainted, 0);
    assert_eq!(repeat.profile.layouts_recomputed, 0);
}

#[test]
fn translation_changes_do_not_change_domain_identity_or_drafts() {
    let en = Locale::parse("en").unwrap();
    let fr = Locale::parse("fr").unwrap();
    let mut catalog = StringCatalog::new(en.clone());
    catalog.insert(en.clone(), "form.email", "Email");
    catalog.insert(fr.clone(), "form.email", "Courriel");
    let resource = ResourceKey::new("form.email");
    let view = |locale: &Locale| {
        text_field(catalog.lookup(locale, &resource).unwrap())
            .key("customer-email")
            .on_click_id("email")
    };
    let mut scene = TestScene::new(bounds());
    scene.render(view(&en));
    let email = id(&scene, "email");
    scene.host.hit_targets.set_focus(Some(email));
    scene.dispatch(UiEvent::Text(TextInputEvent::Insert(
        "draft@example.test".into(),
    )));
    let frame = scene.render(view(&fr));
    assert_eq!(id(&scene, "email"), email);
    assert_eq!(frame.focused, Some(email));
    assert_eq!(
        scene.host.text_field_value(email),
        Some("draft@example.test")
    );
}

#[test]
fn unnamed_scroll_offsets_follow_keyed_containers_through_reordering() {
    let view = |keys: &[&str]| {
        let mut row = hstack(5.);
        for key in keys {
            row = row.push(
                ScrollView::vertical(100., 80., 300.)
                    .push(text(*key).size(100., 300.))
                    .key(*key)
                    .on_click_id(*key),
            );
        }
        row
    };
    let mut scene = TestScene::new(bounds());
    scene.render(view(&["left", "right"]));
    let left = id(&scene, "left");
    assert!(scene
        .host
        .handle_scroll(10., 10., 0., 70., ScrollPhase::Moved));
    scene.render(view(&["right", "left"]));
    assert_eq!(id(&scene, "left"), left);
    assert_eq!(scene.host.scroll_states[&left].offset_y, 70.);
    scene.render(view(&["right"]));
    assert!(!scene.host.scroll_states.contains_key(&left));
}

#[test]
fn unkeyed_named_control_replacements_also_reset_incompatible_state() {
    let mut scene = TestScene::new(bounds());
    scene.render(text_field("single").field_id("editor"));
    scene.host.set_field_value("editor", "old draft");
    scene.host.focus_field("editor");
    scene.render(TextEditor::new("multi", 150., 80.).field_id("editor"));
    assert_eq!(scene.host.field_value("editor"), Some(""));
    assert_eq!(scene.host.hit_targets.focused_id(), None);
}

#[test]
fn keyed_subset_and_order_changes_match_fresh_geometry_and_commands() {
    let keys = ["a", "b", "c", "d"];
    let mut retained = TestScene::new(bounds());
    retained.render(rows(&keys));
    for mask in 0..16 {
        let mut selected: Vec<_> = keys
            .iter()
            .enumerate()
            .filter(|(index, _)| mask & (1 << index) != 0)
            .map(|(_, key)| *key)
            .collect();
        for _ in 0..4 {
            if !selected.is_empty() {
                selected.rotate_left(1);
            }
            let actual = retained.render(rows(&selected));
            let mut fresh = TestScene::new(bounds());
            let expected = fresh.render(rows(&selected));
            assert!(!actual.reconcile.remounted);
            assert_eq!(actual.display_list, expected.display_list, "mask {mask}");
            let hits = |frame: &astra::testing::SceneSnapshot| {
                frame
                    .hit_targets
                    .iter()
                    .map(|target| (target.action.clone(), target.rect))
                    .collect::<Vec<_>>()
            };
            assert_eq!(hits(&actual), hits(&expected), "mask {mask}");
            assert_eq!(retained.host.text_states.len(), selected.len());
        }
    }
}
