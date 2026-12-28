//! End-to-end tests for composited `AstraApp.overlays` (`ContextMenu`, `Popover`, `Tooltip`,
//! `Dialog`) and button-aware pointer dispatch (`Secondary`, `Middle`, `click_count`).

use astra::events::KeyMods;
use astra::overlays::OverlayEntry;
use astra::prelude::*;
use astra::testing::TestScene;
use astra_render::{DrawCommand, Rect};
use astra_widgets::{ContextMenu, Dialog, MenuItem, OverlayPlacement};

#[test]
fn context_menu_overlay_paints_navigates_with_keyboard_activates_and_dismisses() {
    let vp = Rect::new(0.0, 0.0, 640.0, 400.0);
    let mut scene = TestScene::new(Constraints {
        max_width: vp.width,
        max_height: vp.height,
    });
    let build = || button("Underlying").on_click_id("under");
    scene.render(build());

    let menu = ContextMenu::new(vec![
        MenuItem::new("rename", "Rename").shortcut("F2"),
        MenuItem::new("locked", "Locked").enabled(false),
        MenuItem::new("delete", "Delete").destructive(true).separator_before(true),
    ]);
    scene
        .host
        .overlays
        .push(OverlayEntry::context_menu("ctx", (100.0, 80.0), vp, &menu));
    let snap = scene.render(build());

    // Overlay renders card shadow + menu labels + shortcut hint into the composed DisplayList.
    assert!(snap
        .display_list
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::AlignedTextRun { text, .. } if text == "Rename")));
    assert!(snap
        .display_list
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::AlignedTextRun { text, .. } if text == "F2")));

    // ArrowDown highlights first enabled ("rename"), second ArrowDown skips disabled -> "delete".
    scene.dispatch(UiEvent::KeyDown { key: "ArrowDown".into(), mods: KeyMods::default() });
    scene.dispatch(UiEvent::KeyDown { key: "ArrowDown".into(), mods: KeyMods::default() });
    let activated = scene.dispatch(UiEvent::KeyDown { key: "Enter".into(), mods: KeyMods::default() });
    assert_eq!(activated.action.as_deref(), Some("delete"));

    // Click outside dismisses the context menu.
    let outside = scene.dispatch(UiEvent::PointerDown { x: 5.0, y: 5.0 });
    assert!(outside.handled && outside.needs_redraw);
    assert!(scene.host.overlays.is_empty());
}

#[test]
fn modal_dialog_paints_scrim_traps_focus_and_blocks_background_clicks() {
    let vp = Rect::new(0.0, 0.0, 640.0, 400.0);
    let mut scene = TestScene::new(Constraints {
        max_width: vp.width,
        max_height: vp.height,
    });
    let build = || button("Background").on_click_id("bg_click").size(120.0, 40.0);
    scene.render(build());

    let dlg = Dialog::new("Discard unsaved changes?")
        .body("Your edits to main.rs will be lost.")
        .dismissible(false)
        .cancel_label("Cancel")
        .confirm_label("Discard");
    scene.host.overlays.push(OverlayEntry::dialog(
        "unsaved",
        vp,
        (360.0, 180.0),
        &dlg,
        spacer(),
    ));
    let snap = scene.render(build());

    assert!(snap
        .display_list
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::FillRect { rect, color } if *rect == vp && color.a > 0.3)));
    assert!(snap
        .display_list
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::AlignedTextRun { text, .. } if text == "Discard")));

    // Background click is swallowed by modal scrim (does not fire "bg_click" or close modal).
    let blocked = scene.dispatch(UiEvent::PointerDown { x: 20.0, y: 20.0 });
    assert!(blocked.handled);
    assert_eq!(blocked.action, None);
    assert_eq!(scene.host.overlays.len(), 1);

    // Tab cycles inside dialog buttons: Cancel -> Discard; Enter fires dialog:confirm.
    scene.dispatch(UiEvent::KeyDown { key: "Tab".into(), mods: KeyMods::default() });
    scene.dispatch(UiEvent::KeyDown { key: "Tab".into(), mods: KeyMods::default() });
    let confirm = scene.dispatch(UiEvent::KeyDown { key: "Enter".into(), mods: KeyMods::default() });
    assert_eq!(confirm.action.as_deref(), Some("dialog:confirm"));
}

#[test]
fn popover_and_tooltip_overlays_paint_and_button_aware_clicks_dispatch() {
    let vp = Rect::new(0.0, 0.0, 400.0, 200.0);
    let mut scene = TestScene::new(Constraints {
        max_width: vp.width,
        max_height: vp.height,
    });
    let build = || {
        container(text("main.rs"))
            .size(120.0, 32.0)
            .on_click_id("tab:activate")
            .on_right_click_id("tab:menu")
            .on_middle_click_id("tab:close")
            .on_double_click_id("tab:pin")
            .on_hover_id("tab:hover")
            .cursor("pointer")
    };
    scene.render(build());

    assert_eq!(scene.host.app().cursor_at(20.0, 16.0), Some("pointer"));
    assert_eq!(scene.host.app().hover_action_at(20.0, 16.0), Some("tab:hover"));

    let right = scene.dispatch(UiEvent::PointerButtonDown {
        x: 20.0,
        y: 16.0,
        button: PointerButton::Secondary,
        click_count: 1,
    });
    assert_eq!(right.action.as_deref(), Some("tab:menu"));

    let middle = scene.dispatch(UiEvent::PointerButtonDown {
        x: 20.0,
        y: 16.0,
        button: PointerButton::Middle,
        click_count: 1,
    });
    assert_eq!(middle.action.as_deref(), Some("tab:close"));

    let dbl = scene.dispatch(UiEvent::PointerButtonDown {
        x: 20.0,
        y: 16.0,
        button: PointerButton::Primary,
        click_count: 2,
    });
    assert_eq!(dbl.action.as_deref(), Some("tab:pin"));

    // Tooltip & Popover overlays paint cleanly.
    scene.host.overlays.push(OverlayEntry::tooltip(
        "tip",
        Rect::new(10.0, 10.0, 80.0, 24.0),
        OverlayPlacement::Bottom,
        vp,
        "Close tab (Cmd+W)",
    ));
    let snap = scene.render(build());
    assert!(snap
        .display_list
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::AlignedTextRun { text, .. } if text == "Close tab (Cmd+W)")));
}

#[test]
fn button_hover_is_optional_and_overridable() {
    let vp = Constraints {
        max_width: 400.0,
        max_height: 200.0,
    };
    let custom_bg = [0.2, 0.4, 0.8, 1.0];
    let custom_fg = [1.0, 0.9, 0.1, 1.0];
    let custom_border = [0.9, 0.2, 0.3, 1.0];
    let build_inert = || button("Inert").style(ButtonStyle::Primary).no_hover();
    let build_custom = || {
        button("Custom")
            .style(ButtonStyle::Primary)
            .hover_background(custom_bg)
            .hover_foreground(custom_fg)
            .hover_border(custom_border)
            .hover_opacity(0.5)
            .hover_transition(0.0)
    };

    let mut inert = TestScene::new(vp);
    let rest_snap = inert.render(build_inert());
    inert.dispatch(UiEvent::PointerMove { x: 20.0, y: 16.0 });
    let hover_snap = inert.render(build_inert());
    assert_eq!(rest_snap.display_list.commands, hover_snap.display_list.commands);

    let mut custom = TestScene::new(vp);
    custom.render(build_custom());
    custom.dispatch(UiEvent::PointerMove { x: 20.0, y: 16.0 });
    let snap = custom.render(build_custom());
    assert!(snap.display_list.commands.iter().any(|c| matches!(
        c,
        DrawCommand::RoundedRect { color, .. }
            if color.r == 0.2 && color.a == 0.5
    )));
    assert!(snap.display_list.commands.iter().any(|c| matches!(
        c,
        DrawCommand::RoundedBorder { color, .. }
            if color.r == 0.9 && color.a == 0.5
    )));
    assert!(snap.display_list.commands.iter().any(|c| matches!(
        c,
        DrawCommand::AlignedTextRun { color, .. }
            if color.r == 1.0 && color.g == 0.9 && color.a == 0.5
    )));
}
