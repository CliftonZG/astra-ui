//! End-to-end regression tests for accessibility semantics, IME cursor positioning,
//! Japanese/CJK preedit lifecycle, clip-stack balance, and rapid viewport resizes.

use astra::prelude::*;
use astra::render::DrawCommand;
use astra::testing::TestScene;
use astra::text_input::TextInputEvent;
use astra_platform::SemanticsRole;

fn count_clips(dl: &astra::render::DisplayList) -> (usize, usize) {
    let mut pushes = 0;
    let mut pops = 0;
    for cmd in &dl.commands {
        match cmd {
            DrawCommand::PushClip { .. } => pushes += 1,
            DrawCommand::PopClip => pops += 1,
            _ => {}
        }
    }
    (pushes, pops)
}

#[test]
fn semantics_expose_interactive_controls_and_prune_on_unmount() {
    let bounds = Constraints {
        max_width: 640.0,
        max_height: 400.0,
    };
    let mut scene = TestScene::new(bounds);

    let frame = scene.render(
        vstack(12.0)
            .push(text("Settings"))
            .push(button("Save").on_click_id("save"))
            .push(text_field("Display name"))
            .push(checkbox("Enable sync", true))
            .pad(16.0),
    );

    assert!(frame.get_by_label("Settings").is_some());
    let save = frame.get_by_label("Save").expect("Save button semantics");
    assert_eq!(save.role, SemanticsRole::Button);
    assert!(
        matches!(save.bounds, Some([_, _, w, h]) if w > 0 && h > 0),
        "expected positive bounds on Save button, got {:?}",
        save.bounds
    );

    let field = frame
        .get_by_label("Display name")
        .expect("TextField semantics");
    assert_eq!(field.role, SemanticsRole::TextField);
    assert!(
        matches!(field.bounds, Some([_, _, w, h]) if w > 0 && h > 0),
        "expected positive bounds on Display name field, got {:?}",
        field.bounds
    );

    assert!(frame
        .semantics
        .iter()
        .any(|n| n.label.contains("Enable sync") && n.role == SemanticsRole::Checkbox));

    // Unmounting controls must immediately remove their stale semantics nodes.
    let minimal = scene.render(vstack(8.0).push(text("Empty")).pad(16.0));
    assert!(minimal.get_by_label("Save").is_none());
    assert!(minimal.get_by_label("Display name").is_none());
    assert!(minimal.get_by_label("Empty").is_some());
}

#[test]
fn ime_cursor_rect_tracks_focused_text_field_and_handles_japanese_preedit_lifecycle() {
    let bounds = Constraints {
        max_width: 480.0,
        max_height: 240.0,
    };
    let mut scene = TestScene::new(bounds);
    let build = || {
        vstack(12.0)
            .push(text("Survey Input"))
            .push(text_field("Message").size(260.0, 36.0))
            .push(button("Submit").on_click_id("submit"))
            .pad(20.0)
    };

    let first = scene.render(build());
    assert_eq!(
        scene.host.focused_ime_cursor_rect(),
        None,
        "unfocused scene must not advertise an IME cursor rect"
    );
    let field_id = first
        .get_by_label("Message")
        .expect("Message field")
        .id;

    // Click inside the text field via semantics label (`kittest`-style).
    assert!(scene.click_label("Message").is_some());
    assert!(
        scene
            .host
            .semantics
            .get(field_id)
            .is_some_and(|n| n.state.focused),
        "focused TextField must expose state.focused == true in SemanticsTree"
    );

    let rect = scene
        .host
        .focused_ime_cursor_rect()
        .expect("focused TextField must report a valid IME cursor rect");
    assert!(rect.width > 0.0 && rect.height > 0.0);
    assert!(rect.x.is_finite() && rect.y.is_finite());

    // Drive full Japanese IME composition: preedit -> update -> commit -> cancel.
    assert!(scene
        .dispatch(UiEvent::Text(TextInputEvent::ImePreedit(Some("こん".into()))))
        .needs_redraw);
    assert!(scene
        .dispatch(UiEvent::Text(TextInputEvent::ImePreedit(Some("こんに".into()))))
        .needs_redraw);
    assert!(scene
        .dispatch(UiEvent::Text(TextInputEvent::ImeCommit("今日は".into())))
        .needs_redraw);
    assert_eq!(scene.host.text_field_value(field_id), Some("今日は"));

    // Cancelling a second preedit must not alter committed text.
    assert!(scene
        .dispatch(UiEvent::Text(TextInputEvent::ImePreedit(Some("かな".into()))))
        .needs_redraw);
    assert!(scene
        .dispatch(UiEvent::Text(TextInputEvent::ImePreedit(None)))
        .needs_redraw);
    assert_eq!(scene.host.text_field_value(field_id), Some("今日は"));

    // Focusing a button clears the IME cursor rect.
    assert!(scene.click_label("Submit").is_some());
    assert_eq!(scene.host.focused_ime_cursor_rect(), None);
}

#[test]
fn rapid_viewport_resizes_keep_clips_balanced_and_bounds_finite() {
    let sizes = [
        (1280.0, 800.0),
        (320.0, 240.0),
        (1920.0, 1080.0),
        (480.0, 640.0),
        (1024.0, 768.0),
    ];
    let mut scene = TestScene::new(Constraints {
        max_width: 1280.0,
        max_height: 800.0,
    });
    let _ = scene.render(
        vstack(10.0)
            .push(
                hstack(8.0)
                    .push(text("Title").ellipsis())
                    .push(spacer())
                    .push(button("Action").on_click_id("act")),
            )
            .push(text_field("Search"))
            .pad(12.0),
    );

    for (w, h) in sizes {
        let frame = scene
            .resize(Constraints {
                max_width: w,
                max_height: h,
            })
            .expect("mounted scene refreshes on resize");
        let (pushes, pops) = count_clips(&frame.display_list);
        assert_eq!(pushes, pops, "unbalanced clip stack at {w}x{h}");
        for target in scene.host.hit_targets.targets() {
            let r = target.rect;
            assert!(
                r.x.is_finite()
                    && r.y.is_finite()
                    && r.width.is_finite()
                    && r.height.is_finite(),
                "non-finite hit target rect at {w}x{h}"
            );
        }
    }
}
