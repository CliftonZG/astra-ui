use super::*;
use astra::prelude::*;
use astra_platform::AccessibilityAction;
use astra_render::Rect;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct TestRenderer {
    submissions: Rc<RefCell<Vec<Option<Rect>>>>,
}

impl AppRenderer for TestRenderer {
    fn set_clear_color(&mut self, _: f64, _: f64, _: f64, _: f64) {}
    fn set_effect_quality(&mut self, _: EffectQuality) {}
    fn on_resize(&mut self, _: u32, _: u32) {}
    fn render_frame(&mut self, frame: FrameContext<'_>) {
        self.submissions.borrow_mut().push(frame.damage);
    }
}

fn run<V: View, B: FnMut() -> V>(build: B) -> ManagedApp<B> {
    let mut app = ManagedApp::new(AppConfig::default(), build);
    app.backend = Some(Box::<TestRenderer>::default());
    app.render_now();
    app
}

fn key(key: &str) -> UiEvent {
    UiEvent::KeyDown {
        key: key.into(),
        mods: Default::default(),
    }
}

#[test]
fn managed_redraw_retains_focus_and_does_no_redundant_layout() {
    let count = signal(0);
    let mut app = run(move || {
        col![4.;
            txt!("Count: {}", count.get()),
            button("Increment").on_click(move || count.update(|n| *n += 1)),
        ]
    });
    app.dispatch(key("Tab"));
    let focused = app.astra.hit_targets.focused_id();
    assert!(focused.is_some());
    app.render_now();
    let profile = app.astra.devtools.last_frame().unwrap();
    assert_eq!(
        (profile.layouts_recomputed, profile.nodes_repainted),
        (0, 0)
    );
    assert_eq!(app.astra.hit_targets.focused_id(), focused);
    app.dispatch(key("Enter"));
    assert_eq!(count.get(), 1);
}

#[test]
fn disabled_slider_ignores_pointer_capture() {
    let level = signal(0.1);
    let mut app = run(move || slider_bind(level, 0., 1.).size(100., 24.).disabled(true));
    app.dispatch(UiEvent::PointerDown { x: 75., y: 12. });
    app.dispatch(UiEvent::PointerMove { x: 60., y: 12. });
    app.dispatch(UiEvent::PointerUp);
    assert_eq!(level.get(), 0.1);
}

#[test]
fn unchanged_frames_skip_submission_and_exposure_forces_a_full_present() {
    let builds = signal(0);
    let mut app = ManagedApp::new(AppConfig::default(), move || {
        builds.update(|n| *n += 1);
        button("OK").size(100., 36.)
    });
    let renderer = TestRenderer::default();
    let submissions = renderer.submissions.clone();
    app.backend = Some(Box::new(renderer));
    app.render_now();
    app.render_now();
    assert_eq!(&*submissions.borrow(), &[None]);
    app.dispatch(key("Tab"));
    assert_eq!(
        builds.get(),
        2,
        "focus changes only refresh the mounted view"
    );
    assert_eq!(submissions.borrow()[1], Some(Rect::new(0., 0., 100., 36.)));
    app.draw(render::FrameRequest::Expose);
    assert_eq!(submissions.borrow()[2], None);
}

#[test]
fn field_submit_rebuilds_the_view_with_the_new_value() {
    let value = signal(String::new());
    let submitted = signal(String::new());
    let mut app = run(move || {
        col![8.;
            text_field_bind("Message", value).on_text_submit(move |text| submitted.set(text)),
            txt!("Draft: {}", value.get()),
            txt!("Sent: {}", submitted.get()),
        ]
    });
    app.dispatch(key("Tab"));
    app.dispatch(key("a"));
    assert_eq!(app.astra.semantics.get(3).unwrap().label, "Draft: a");
    app.dispatch(key("Enter"));
    assert_eq!(app.astra.semantics.get(4).unwrap().label, "Sent: a");
}

#[test]
fn pointer_keyboard_touch_and_accessibility_activate_the_same_handler_once() {
    let clicks = signal(0);
    let mut app = run(move || {
        button("Save")
            .size(100., 36.)
            .on_click(move || clicks.update(|n| *n += 1))
    });
    app.dispatch(UiEvent::PointerDown { x: 35., y: 18. });
    app.dispatch(UiEvent::PointerUp);
    assert_eq!(clicks.get(), 1);
    app.dispatch(key("Enter"));
    assert_eq!(clicks.get(), 2);
    app.dispatch(UiEvent::TouchDown {
        id: 5,
        x: 35.,
        y: 18.,
    });
    app.dispatch(UiEvent::TouchUp {
        id: 5,
        x: 35.,
        y: 18.,
    });
    assert_eq!(clicks.get(), 3);
    let out = app
        .astra
        .dispatch_accessibility_action(1, AccessibilityAction::Press);
    app.apply_outcome(&out, false);
    assert_eq!(clicks.get(), 4);
}

#[test]
fn slider_capture_survives_redraw_and_ends_when_disabled() {
    let level = signal(0.);
    let disabled = signal(false);
    let mut app = run(move || {
        slider_bind(level, 0., 1.)
            .size(100., 24.)
            .disabled(disabled.get())
    });
    app.dispatch(UiEvent::PointerDown { x: 25., y: 12. });
    app.render_now();
    app.dispatch(UiEvent::PointerMove { x: 75., y: 12. });
    assert_eq!(level.get(), 0.75);
    app.dispatch(key("ArrowUp"));
    assert_eq!(level.get(), 0.8);
    let out = app
        .astra
        .dispatch_accessibility_action(1, AccessibilityAction::Decrement);
    app.apply_outcome(&out, false);
    assert_eq!(level.get(), 0.75);
    disabled.set(true);
    app.render_now();
    app.dispatch(UiEvent::PointerMove { x: 10., y: 12. });
    app.dispatch(key("ArrowDown"));
    assert!(
        !app.astra
            .dispatch_accessibility_action(1, AccessibilityAction::Decrement)
            .handled
    );
    assert_eq!(level.get(), 0.75);
}

#[test]
fn toggle_bindings_publish_checked_state_after_keyboard_activation() {
    let notifications = signal(false);
    let email = signal(true);
    let mut app = run(move || {
        col![8.;
            switch_bind("Notifications", notifications),
            checkbox_bind("Email", email),
        ]
    });
    for _ in 0..2 {
        app.dispatch(key("Tab"));
        app.dispatch(key("Space"));
    }
    assert!(notifications.get() && !email.get());
    assert_eq!(
        app.astra.semantics.get(2).unwrap().state.checked,
        Some(true)
    );
    assert_eq!(
        app.astra.semantics.get(3).unwrap().state.checked,
        Some(false)
    );
}
