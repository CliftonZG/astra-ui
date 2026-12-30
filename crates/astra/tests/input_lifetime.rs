use astra::events::KeyMods;
use astra::overlays::OverlayEntry;
use astra::prelude::*;
use astra::render::Rect;
use astra::text_input::TextInputEvent;
use astra::widgets::Dialog;

const BOUNDS: Constraints = Constraints {
    max_width: 480.,
    max_height: 320.,
};

fn app() -> AstraApp {
    AstraApp::new(ThemeTokens::dark(), StyleSheet::default())
}

fn key(key: &str) -> UiEvent {
    UiEvent::KeyDown {
        key: key.into(),
        mods: KeyMods::default(),
    }
}

#[test]
fn typing_updates_the_signal_before_the_builder_runs_and_reset_wins() {
    let mut app = app();
    let value = signal(String::new());
    let build = || text_field_bind_id("Search", "query", value);
    app.mount_and_render(build(), BOUNDS);
    assert!(app.focus_field("query"));
    app.dispatch_event(key("a"));
    assert_eq!(value.get(), "a");
    app.reconcile_and_render(build(), BOUNDS);
    app.dispatch_event(key("b"));
    value.set(String::new());
    app.reconcile_and_render(build(), BOUNDS);
    assert_eq!(app.field_value("query"), Some(""));
    assert_eq!(value.get(), "");
}

#[test]
fn removing_a_bound_field_preserves_the_model_and_other_hosts() {
    let (mut left, mut right) = (app(), app());
    let a = signal("first".to_owned());
    let b = signal("second".to_owned());
    let field = |value| text_field_bind_id("Title", "title", value);
    left.mount_and_render(field(a), BOUNDS);
    right.mount_and_render(field(b), BOUNDS);
    left.mount_and_render(text("Other page"), BOUNDS);
    left.mount_and_render(field(a), BOUNDS);
    left.reconcile_and_render(field(a), BOUNDS);
    assert_eq!(left.field_value("title"), Some("first"));
    assert_eq!(right.field_value("title"), Some("second"));
    assert_eq!(a.get(), "first");
}

#[test]
fn disabled_or_modal_background_fields_reject_keyboard_and_ime() {
    let mut app = app();
    let field = |disabled| text_field("Draft").field_id("draft").disabled(disabled);
    app.mount_and_render(field(false), BOUNDS);
    assert!(app.focus_field("draft"));
    app.refresh(BOUNDS);
    assert!(app.semantics.get(1).unwrap().state.focused);
    app.overlays.push(OverlayEntry::dialog(
        "confirm",
        Rect::new(0., 0., 480., 320.),
        (260., 140.),
        &Dialog::new("Discard?").dismissible(false),
        spacer(),
    ));
    app.refresh(BOUNDS);
    assert!(!app.semantics.get(1).unwrap().state.focused);
    assert!(app.focused_ime_cursor_rect().is_none());
    app.dispatch_event(key("Tab"));
    app.dispatch_event(key("x"));
    app.dispatch_event(UiEvent::Text(TextInputEvent::ImeCommit("字".into())));
    assert_eq!(app.field_value("draft"), Some(""));
    app.overlays.clear();
    app.refresh(BOUNDS);
    assert!(app.semantics.get(1).unwrap().state.focused);
    app.mount_and_render(field(true), BOUNDS);
    assert!(!app.focus_field("draft"));
    app.dispatch_event(key("y"));
    assert_eq!(app.field_value("draft"), Some(""));
}

#[test]
fn showing_a_modal_cancels_background_pointer_and_touch_capture() {
    let mut app = app();
    let level = signal(0.);
    app.mount_and_render(slider_bind(level, 0., 1.).size(100., 28.), BOUNDS);
    app.dispatch_event(UiEvent::PointerDown { x: 25., y: 14. });
    app.dispatch_event(UiEvent::TouchDown {
        id: 10,
        x: 25.,
        y: 14.,
    });
    assert_eq!(level.get(), 0.25);
    app.overlays.push(OverlayEntry::dialog(
        "confirm",
        Rect::new(0., 0., 480., 320.),
        (260., 140.),
        &Dialog::new("Continue?"),
        spacer(),
    ));
    app.refresh(BOUNDS);
    app.overlays.clear();
    app.refresh(BOUNDS);
    assert_eq!(app.active_touch_count(), 0);
    app.dispatch_event(UiEvent::PointerMove { x: 80., y: 14. });
    assert_eq!(level.get(), 0.25);
}

#[test]
fn resize_handles_keep_their_drag_and_clamp_each_direction() {
    let mut app = app();
    let left = signal(50.);
    let right = signal(50.);
    let build = || {
        row![4.;
            column_resize_handle("first", 60., left, 20., 75., Color::BLUE),
            column_resize_handle_trailing("last", 60., right, 20., 75., Color::BLUE),
        ]
    };
    app.reconcile_and_render(build(), BOUNDS);
    for x in [3., 13.] {
        app.dispatch_event(UiEvent::PointerDown { x, y: 10. });
        app.reconcile_and_render(build(), BOUNDS);
        app.dispatch_event(UiEvent::PointerMove { x: x + 40., y: 10. });
        app.dispatch_event(UiEvent::PointerUp);
    }
    assert_eq!((left.get(), right.get()), (75., 20.));
}

#[test]
fn checkable_controls_expose_names_and_state_separately() {
    let mut app = app();
    app.mount_and_render(checkbox("Subscribed", true), BOUNDS);
    let node = app.semantics.get(1).unwrap();
    assert_eq!(node.label, "Subscribed");
    assert_eq!(node.state.checked, Some(true));
    app.reconcile_and_render(checkbox("Subscribed", false), BOUNDS);
    assert_eq!(app.semantics.get(1).unwrap().state.checked, Some(false));
}

#[test]
fn segment_selection_does_not_corrupt_click_ids() {
    let mut app = app();
    let clicks = signal(0);
    let tabs = segmented_control(["All", "Unread"], 0)
        .size(160., 40.)
        .on_click(move || clicks.update(|n| *n += 1));
    app.mount_and_render(tabs, BOUNDS);
    let event = app.dispatch_event(UiEvent::PointerDown { x: 126., y: 20. });
    assert!(invoke_click_handler(&event.action.unwrap()));
    assert_eq!(clicks.get(), 1);
}

#[test]
fn pointer_handlers_belong_to_their_mounted_canvas() {
    let (mut left, mut right) = (app(), app());
    let a = signal(0);
    let b = signal(0);
    let chart = |counter: astra::reactive::CxSignal<i32>| {
        interactive_canvas_view(
            "graph",
            120.,
            40.,
            |_, _| {},
            move |_| counter.update(|n| *n += 1),
        )
    };
    let (first, second) = (chart(a), chart(b));
    left.mount_and_render(first, BOUNDS);
    right.mount_and_render(second, BOUNDS);
    left.dispatch_event(UiEvent::PointerDown { x: 20., y: 20. });
    left.reconcile_and_render(chart(a), BOUNDS);
    left.dispatch_event(UiEvent::PointerMove { x: 30., y: 20. });
    left.mount_and_render(text("Other page"), BOUNDS);
    left.dispatch_event(UiEvent::PointerMove { x: 40., y: 20. });
    assert_eq!((a.get(), b.get()), (2, 0));
}
