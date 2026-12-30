use super::events::KeyMods;
use super::overlays::OverlayEntry;
use super::prelude::*;
use super::rich_widgets::ImageFit;
use super::scroll::ScrollSpec;
use super::text_input::TextInputEvent;
use astra_render::DrawCommand;
use astra_widgets::{ScrollAxis, ScrollPhase, Shortcut, TextField};

#[component]
fn counter_view(count: i32) -> impl View {
    VStack::new(16.0)
        .push(Text::new("My Counter").font_size(28.0).bold())
        .push(Text::new(format!("Count: {count}")).font_size(20.0))
        .push(
            Button::new("Increment")
                .style(ButtonStyle::Primary)
                .on_click_id("inc"),
        )
        .padding(24.0)
        .width_fill()
}

#[test]
fn mounted_targets_preserve_overlapping_repeated_actions() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let root = zstack()
        .push(box_view().size(80.0, 40.0).on_click_id("open"))
        .push(box_view().size(40.0, 20.0).on_click_id("open"));
    app.mount_and_render(
        root,
        Constraints {
            max_width: 80.0,
            max_height: 40.0,
        },
    );
    let targets = app.hit_targets.targets();
    assert_eq!(targets.len(), 2);
    assert_eq!(app.hit_targets.hit_test(10.0, 10.0), targets.last());
    assert_eq!(app.hit_targets.hit_test(60.0, 10.0), targets.first());
}

#[test]
fn second_frame_reuses_clean_nodes() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 800.0,
        max_height: 600.0,
    };
    let first = app.mount_and_render(counter_view(0), constraints);
    assert_eq!(first.nodes_repainted, 4);
    assert_eq!(first.nodes_reused, 0);

    let second = app.render_frame(1, constraints);
    assert_eq!(second.styles_recalculated, 0);
    assert_eq!(second.layouts_recomputed, 0);
    assert_eq!(second.nodes_repainted, 0);
    assert_eq!(second.nodes_reused, 4);
}

#[test]
fn real_layout_sync_painting_hover_and_click_work_end_to_end() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 800.0,
        max_height: 600.0,
    };
    app.mount_and_render(counter_view(42), constraints);

    let title_r = app.layout.rect(2).unwrap();
    let count_r = app.layout.rect(3).unwrap();
    let btn_r = app.layout.rect(4).unwrap();
    assert!(count_r.y > title_r.y);
    assert!(btn_r.y > count_r.y);

    let has_aligned_text = app
        .display_list()
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::AlignedTextRun { text, .. } if text == "Increment"));
    assert!(has_aligned_text, "expected real Button text in DisplayList");

    let bx = btn_r.x + btn_r.width * 0.5;
    let by = btn_r.y + btn_r.height * 0.5;
    assert_eq!(app.pointer_move(bx, by), Some(4));
    let hover_frame = app.render_frame(1, constraints);
    assert_eq!(hover_frame.nodes_repainted, 1);
    assert_eq!(hover_frame.nodes_reused, 3);

    assert_eq!(app.pointer_click(bx, by).as_deref(), Some("inc"));
    assert_eq!(app.hit_targets.focused_id(), Some(4));
}

#[test]
fn ergonomic_builders_and_layout_macros_mount_cleanly() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let view = col![12.0;
        text("Preferences").font_size(22.0),
        row![8.0;
            switch("Liquid Glass", true),
            checkbox("Reduce Motion", false),
            slider(0.5, 0.0, 1.0),
            progress_bar(0.75),
            button("Apply").style(ButtonStyle::Primary),
        ],
    ]
    .padding(16.0);

    let first = app.mount_and_render(
        view,
        Constraints {
            max_width: 960.0,
            max_height: 600.0,
        },
    );
    assert_eq!(first.nodes_repainted, 8);
    assert_eq!(app.semantics.len(), 8);
}

#[test]
fn reconcile_and_render_patches_only_changed_node_without_remount() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 800.0,
        max_height: 600.0,
    };

    let _ = app.reconcile_and_render(counter_view(1), constraints);
    assert!(app.last_reconcile_stats().remounted);

    let patched = app.reconcile_and_render(counter_view(2), constraints);
    let rstats = app.last_reconcile_stats();
    assert!(!rstats.remounted);
    assert_eq!(rstats.patched, 1);
    assert_eq!(rstats.unchanged, 3);
    assert_eq!(patched.nodes_repainted, 1);
    assert_eq!(patched.nodes_reused, 3);

    let noop = app.reconcile_and_render(counter_view(2), constraints);
    assert_eq!(app.last_reconcile_stats().patched, 0);
    assert_eq!(noop.nodes_repainted, 0);
    assert_eq!(noop.nodes_reused, 4);

    let expanded = VStack::new(16.0)
        .push(Text::new("My Counter").font_size(28.0).bold())
        .push(Text::new("Count: 2").font_size(20.0))
        .push(
            Button::new("Increment")
                .style(ButtonStyle::Primary)
                .on_click_id("inc"),
        )
        .push(Text::new("Extra"))
        .padding(24.0)
        .width_fill();
    let remount = app.reconcile_and_render(expanded, constraints);
    assert!(app.last_reconcile_stats().remounted);
    assert_eq!(remount.nodes_repainted, 5);
}

#[test]
fn text_field_editing_selection_undo_redo_and_click_caret() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 800.0,
        max_height: 600.0,
    };
    let view = col![12.0;
        text("Form"),
        TextField { placeholder: "Type here...".into() },
    ]
    .padding(16.0);
    app.mount_and_render(view, constraints);

    let tf_r = app.layout.rect(3).unwrap();
    app.pointer_click(tf_r.x + 20.0, tf_r.y + tf_r.height * 0.5);
    assert_eq!(app.hit_targets.focused_id(), Some(3));

    assert!(app.handle_text_event(TextInputEvent::Insert("Hello Astra".into())));
    assert_eq!(app.text_field_value(3), Some("Hello Astra"));
    let typed_frame = app.render_frame(1, constraints);
    assert_eq!(typed_frame.nodes_repainted, 1);
    assert_eq!(typed_frame.nodes_reused, 2);

    assert!(app.handle_text_event(TextInputEvent::SelectAll));
    assert!(app.handle_text_event(TextInputEvent::Backspace));
    assert_eq!(app.text_field_value(3), Some(""));

    assert!(app.handle_text_event(TextInputEvent::Undo));
    assert_eq!(app.text_field_value(3), Some("Hello Astra"));
    assert!(app.handle_text_event(TextInputEvent::Redo));
    assert_eq!(app.text_field_value(3), Some(""));
    assert!(app.handle_text_event(TextInputEvent::Undo));

    // Clicking at x=0 inside the field places caret at byte 0.
    app.pointer_click(tf_r.x + 4.0, tf_r.y + tf_r.height * 0.5);
    assert_eq!(app.text_states[&3].cursor, 0);
}

#[test]
fn lazy_column_and_row_scroll_axis_locked_and_dirty_only_self() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 800.0,
        max_height: 600.0,
    };
    let view = col![12.0;
        text("Gallery"),
        lazy_row(400.0, 120.0, 5000, 100.0),
    ]
    .padding(16.0);
    app.mount_and_render(view, constraints);

    let row_r = app.layout.rect(3).unwrap();
    // Initial scroll locks Vertical, subsequent diagonal horizontal jitter must not snap back.
    assert!(app.handle_scroll(
        row_r.x + 10.0,
        row_r.y + 10.0,
        -2.0,
        80.0,
        ScrollPhase::Started
    ));
    assert!(app.handle_scroll(
        row_r.x + 10.0,
        row_r.y + 10.0,
        -40.0,
        20.0,
        ScrollPhase::Moved
    ));
    assert_eq!(app.scroll_states[&3].offset_x, 100.0);
    assert_eq!(
        app.scroll_states[&3].locked_axis(),
        Some(ScrollAxis::Vertical)
    );
    assert!(!app.handle_scroll(row_r.x + 10.0, row_r.y + 10.0, 0.0, 0.0, ScrollPhase::Ended));
    assert_eq!(app.scroll_states[&3].locked_axis(), None);

    // Only the LazyRow node should repaint after scrolling.
    let frame = app.render_frame(1, constraints);
    assert_eq!(frame.nodes_repainted, 1);
    assert_eq!(frame.nodes_reused, 2);

    // Verify O(1) visible range calculation from ScrollSpec.
    let spec = ScrollSpec::decode(
        app.layout
            .rect(3)
            .map(|_| "H,400.0,120.0,500000.0,100.0,5000,2")
            .unwrap(),
    )
    .unwrap();
    let (start, end, _) = spec.visible_range(&app.scroll_states[&3]);
    assert_eq!(start, 0);
    assert_eq!(end, 8);
}

#[test]
fn dispatch_event_handles_tab_focus_activation_shortcuts_and_text_input() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    app.shortcuts
        .bind(Shortcut::cmd_or_ctrl("k"), "command_palette".into());
    let constraints = Constraints {
        max_width: 800.0,
        max_height: 600.0,
    };
    let view = col![12.0;
        button("Save").on_click_id("save"),
        TextField { placeholder: "Name...".into() },
    ]
    .padding(16.0);
    app.mount_and_render(view, constraints);

    // Tab focuses first focusable node (Button "Save"), Enter activates its action.
    let tab1 = app.dispatch_event(UiEvent::KeyDown {
        key: "Tab".into(),
        mods: KeyMods::default(),
    });
    assert!(tab1.handled && tab1.needs_redraw);
    assert_eq!(app.hit_targets.focused_id(), Some(2));

    let enter = app.dispatch_event(UiEvent::KeyDown {
        key: "Enter".into(),
        mods: KeyMods::default(),
    });
    assert_eq!(enter.action.as_deref(), Some("save"));

    // Next Tab moves to TextField; typing routes through handle_text_event.
    app.dispatch_event(UiEvent::KeyDown {
        key: "Tab".into(),
        mods: KeyMods::default(),
    });
    assert_eq!(app.hit_targets.focused_id(), Some(3));
    app.dispatch_event(UiEvent::KeyDown {
        key: "A".into(),
        mods: KeyMods::default(),
    });
    assert_eq!(app.text_field_value(3), Some("A"));

    // Global shortcut fires regardless of focus.
    let sc = app.dispatch_event(UiEvent::KeyDown {
        key: "k".into(),
        mods: KeyMods {
            primary: true,
            shift: false,
            alt: false,
        },
    });
    assert_eq!(sc.action.as_deref(), Some("command_palette"));

    // Shift+Tab wraps back to Button "Save"; Escape clears focus.
    app.dispatch_event(UiEvent::KeyDown {
        key: "Tab".into(),
        mods: KeyMods {
            primary: false,
            shift: true,
            alt: false,
        },
    });
    assert_eq!(app.hit_targets.focused_id(), Some(2));
    app.dispatch_event(UiEvent::KeyDown {
        key: "Escape".into(),
        mods: KeyMods::default(),
    });
    assert_eq!(app.hit_targets.focused_id(), None);
}

mod widgets;
