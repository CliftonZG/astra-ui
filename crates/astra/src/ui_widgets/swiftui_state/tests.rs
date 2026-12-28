use super::*;
use std::fs;
use std::rc::Rc;
use astra_reactive::Effect;
use astra_widgets::{clear_click_handlers, invoke_click_handler, Button};
use std::cell::Cell;

#[derive(Debug, Clone, PartialEq, Eq)]
enum LoginField {
    Email,
    Password,
}

#[test]
fn focus_state_switches_clears_and_notifies_reactive_effects() {
    let rt = ReactiveRuntime::new();
    let scope = rt.create_scope(None);
    let focus = FocusState::<LoginField>::with_runtime(&rt);

    let notifications = Rc::new(Cell::new(0u32));
    let focus_c = focus.clone();
    let notif_c = Rc::clone(&notifications);
    let _eff = Effect::new(&rt, scope, move || {
        let _ = focus_c.focused();
        notif_c.set(notif_c.get() + 1);
    });

    assert_eq!(focus.focused(), None);
    assert!(!focus.is_focused(&LoginField::Email));
    assert_eq!(notifications.get(), 1);

    focus.focus(LoginField::Email);
    assert_eq!(focus.focused(), Some(LoginField::Email));
    assert!(focus.is_focused(&LoginField::Email));
    assert!(!focus.is_focused(&LoginField::Password));
    assert_eq!(notifications.get(), 2);

    // Redundant focus on the same field does not re-notify.
    focus.focus(LoginField::Email);
    assert_eq!(notifications.get(), 2);

    focus.focus(LoginField::Password);
    assert!(focus.is_focused(&LoginField::Password));
    assert_eq!(notifications.get(), 3);

    focus.clear();
    assert_eq!(focus.focused(), None);
    assert_eq!(notifications.get(), 4);

    // Redundant clear does not re-notify.
    focus.clear();
    assert_eq!(notifications.get(), 4);
}

#[test]
fn focus_state_bind_field_marks_selected_and_focuses_on_click() {
    clear_click_handlers();
    let focus = FocusState::<LoginField>::new();

    let mut next_id = 1;
    let email_node = focus
        .bind_field(LoginField::Email, Button::new("Email"))
        .into_node(&mut next_id);
    assert_eq!(email_node.modifiers.selected, Some(false));
    let action_id = email_node
        .modifiers
        .on_click
        .expect("bind_field attaches click focus action");

    assert!(invoke_click_handler(&action_id));
    assert_eq!(focus.focused(), Some(LoginField::Email));

    let rebuilt = focus
        .bind_field(LoginField::Email, Button::new("Email"))
        .into_node(&mut next_id);
    assert_eq!(rebuilt.modifiers.selected, Some(true));
    clear_click_handlers();
}

#[test]
fn task_lifecycle_handles_appear_id_change_dedup_and_disappear() {
    let mut lifecycle = TaskLifecycle::<String>::new();
    let events: std::cell::RefCell<Vec<String>> = std::cell::RefCell::new(Vec::new());

    assert!(!lifecycle.is_active());
    assert_eq!(lifecycle.current_id(), None);

    // First appear starts without cancelling.
    let started = lifecycle.on_appear_or_id_change(
        "user-1".to_owned(),
        || events.borrow_mut().push("cancel".to_owned()),
        |id| events.borrow_mut().push(format!("start:{id}")),
    );
    assert!(started);
    assert!(lifecycle.is_active());
    assert_eq!(lifecycle.current_id().map(String::as_str), Some("user-1"));

    // Same ID is a no-op.
    let restarted = lifecycle.on_appear_or_id_change(
        "user-1".to_owned(),
        || events.borrow_mut().push("cancel".to_owned()),
        |id| events.borrow_mut().push(format!("start:{id}")),
    );
    assert!(!restarted);

    // Different ID cancels previous then starts new.
    let switched = lifecycle.on_appear_or_id_change(
        "user-2".to_owned(),
        || events.borrow_mut().push("cancel".to_owned()),
        |id| events.borrow_mut().push(format!("start:{id}")),
    );
    assert!(switched);
    assert_eq!(lifecycle.current_id().map(String::as_str), Some("user-2"));

    // Disappear cancels once; repeated disappear is a no-op.
    assert!(lifecycle.on_disappear(|| events.borrow_mut().push("cancel".to_owned())));
    assert!(!lifecycle.is_active());
    assert!(!lifecycle.on_disappear(|| events.borrow_mut().push("cancel".to_owned())));

    assert_eq!(
        *events.borrow(),
        vec!["start:user-1", "cancel", "start:user-2", "cancel"]
    );
}

#[test]
fn change_observer_deduplicates_and_tracks_previous_values() {
    let mut observer = ChangeObserver::<i32>::new();
    let mut changes = Vec::new();

    // Baseline observation does not fire.
    assert!(!observer.check(10, |old, new| changes.push((*old, *new))));
    assert_eq!(observer.last(), Some(&10));

    // Equal value is deduplicated.
    assert!(!observer.check(10, |old, new| changes.push((*old, *new))));

    // Divergent values fire with exact (old, new) pairs.
    assert!(observer.check(20, |old, new| changes.push((*old, *new))));
    assert!(!observer.check(20, |old, new| changes.push((*old, *new))));
    assert!(observer.check(35, |old, new| changes.push((*old, *new))));

    assert_eq!(changes, vec![(10, 20), (20, 35)]);
}

#[test]
fn change_observer_with_initial_fires_on_first_divergent_value() {
    let mut observer = ChangeObserver::with_initial("light".to_owned());
    let mut seen = None;

    assert!(!observer.check("light".to_owned(), |_, _| panic!("should not fire")));
    assert!(observer.check("dark".to_owned(), |old, new| {
        seen = Some((old.clone(), new.clone()));
    }));
    assert_eq!(seen, Some(("light".to_owned(), "dark".to_owned())));

    observer.reset();
    assert_eq!(observer.last(), None);
    assert!(!observer.check("system".to_owned(), |_, _| panic!("baseline after reset")));
}

#[test]
fn app_storage_round_trips_with_memory_and_syncs_signal() {
    let rt = ReactiveRuntime::new();
    let scope = rt.create_scope(None);
    let backend = MemoryStorage::new();

    let count = AppStorage::with_runtime(&rt, "launch_count", 1u32, backend.clone());
    let seen = Rc::new(Cell::new(0u32));
    let sig = count.signal().clone();
    let seen_c = Rc::clone(&seen);
    let _eff = Effect::new(&rt, scope, move || {
        seen_c.set(sig.get());
    });

    assert_eq!(count.get(), 1);
    assert_eq!(seen.get(), 1);

    count.set(7);
    assert_eq!(count.get(), 7);
    assert_eq!(seen.get(), 7);
    assert_eq!(backend.get("launch_count").as_deref(), Some("7"));

    // New AppStorage instance hydrates the persisted value instead of the default.
    let reloaded = AppStorage::new("launch_count", 1u32, backend);
    assert_eq!(reloaded.get(), 7);
}

#[test]
fn scene_storage_isolates_scenes_on_shared_backend() {
    let backend = MemoryStorage::new();
    let win_a = SceneStorage::new("window-a", "selected_tab", 0usize, backend.clone());
    let win_b = SceneStorage::new("window-b", "selected_tab", 0usize, backend.clone());

    win_a.set(2);
    win_b.set(5);

    assert_eq!(win_a.storage_key(), "scene:window-a:selected_tab");
    assert_eq!(win_b.storage_key(), "scene:window-b:selected_tab");
    assert_eq!(win_a.get(), 2);
    assert_eq!(win_b.get(), 5);

    // Reloading each scene recovers its own isolated value.
    let win_a_reloaded = SceneStorage::new("window-a", "selected_tab", 0usize, backend.clone());
    let win_b_reloaded = SceneStorage::new("window-b", "selected_tab", 0usize, backend);
    assert_eq!(win_a_reloaded.get(), 2);
    assert_eq!(win_b_reloaded.get(), 5);
}

#[test]
fn file_key_value_storage_persists_and_escapes_special_characters() {
    let dir = std::env::temp_dir().join(format!(
        "astra_swiftui_state_test_{}",
        std::process::id()
    ));
    let path = dir.join("prefs.kv");
    let _ = fs::remove_dir_all(&dir);

    {
        let store = FileKeyValueStorage::new(&path);
        let theme = AppStorage::new("ui.theme", "light".to_owned(), store.clone());
        let note = AppStorage::new("note=draft", String::new(), store);

        theme.set("dark".to_owned());
        note.set("line1\nline2=ok\\done".to_owned());
    }

    // Fresh FileKeyValueStorage reads back from disk losslessly.
    let reopened = FileKeyValueStorage::new(&path);
    let theme = AppStorage::new("ui.theme", "light".to_owned(), reopened.clone());
    let note = AppStorage::new("note=draft", String::new(), reopened);

    assert_eq!(theme.get(), "dark");
    assert_eq!(note.get(), "line1\nline2=ok\\done");

    let _ = fs::remove_dir_all(&dir);
}
