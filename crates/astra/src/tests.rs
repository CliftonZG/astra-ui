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

#[test]
fn spacer_icon_dot_and_color_modifiers_compose_declaratively() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 600.0,
        max_height: 40.0,
    };
    let bar = col![0.0;
        divider().foreground([0.3, 0.3, 0.35, 1.0]),
        row![6.0;
            dot(7.0).background([0.2, 0.8, 0.4, 1.0]),
            text("main.rs").text_size(11.0).foreground([0.9, 0.9, 0.95, 1.0]),
            spacer(),
            icon("git_branch", 13.0).foreground([0.6, 0.65, 0.72, 1.0]),
            text("main").text_size(11.0),
        ]
        .align_items(CrossAlign::Center)
        .fill_width(),
    ]
    .fill_width();
    app.mount_and_render(bar, constraints);

    let left_dot = app.layout.rect(4).unwrap();
    let right_branch = app.layout.rect(8).unwrap();
    assert_eq!(left_dot.width, 7.0);
    assert!(
        right_branch.x > 450.0,
        "spacer should push branch label right, got {}",
        right_branch.x
    );
    assert!(app
        .display_list()
        .commands
        .iter()
        .any(|c| matches!(c, astra_render::DrawCommand::Hairline { .. })));
    assert!(app.display_list().commands.iter().any(
        |c| matches!(c, astra_render::DrawCommand::Icon { name, .. } if name == "git_branch")
    ));
}

#[test]
fn text_field_drag_select_multi_click_and_clipboard_work() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 800.0,
        max_height: 600.0,
    };
    let view = col![12.0; TextField { placeholder: "Edit...".into() }].padding(16.0);
    app.mount_and_render(view, constraints);

    let tf_r = app.layout.rect(2).unwrap();
    let mid_y = tf_r.y + tf_r.height * 0.5;
    app.dispatch_event(UiEvent::PointerDown {
        x: tf_r.x + 12.0,
        y: mid_y,
    });
    app.dispatch_event(UiEvent::PointerUp);
    assert!(app.handle_text_event(TextInputEvent::Insert("hello world".into())));

    // Double-click near right half selects "world".
    app.dispatch_event(UiEvent::PointerMultiClick {
        x: tf_r.x + 90.0,
        y: mid_y,
        count: 2,
    });
    assert_eq!(app.text_states[&2].selected_text(), Some("world"));

    // Cmd+C copies, Cmd+X cuts, Cmd+V pastes back.
    let cmd = KeyMods {
        primary: true,
        shift: false,
        alt: false,
    };
    app.dispatch_event(UiEvent::KeyDown {
        key: "c".into(),
        mods: cmd,
    });
    assert_eq!(app.clipboard.read_text().as_deref(), Some("world"));
    app.dispatch_event(UiEvent::KeyDown {
        key: "x".into(),
        mods: cmd,
    });
    assert_eq!(app.text_field_value(2), Some("hello "));
    app.dispatch_event(UiEvent::KeyDown {
        key: "v".into(),
        mods: cmd,
    });
    assert_eq!(app.text_field_value(2), Some("hello world"));

    // Drag selection from left edge to far right selects the full buffer.
    app.dispatch_event(UiEvent::PointerDown {
        x: tf_r.x + 10.0,
        y: mid_y,
    });
    app.dispatch_event(UiEvent::PointerMove {
        x: tf_r.x + 240.0,
        y: mid_y,
    });
    app.dispatch_event(UiEvent::PointerUp);
    assert_eq!(app.text_states[&2].selected_text(), Some("hello world"));
}

#[test]
fn container_box_sizing_bounds_border_and_overlapping_zstack() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 800.0,
        max_height: 600.0,
    };
    let card = container(text("Badge"))
        .size(180.0, 60.0)
        .pad(12.0)
        .rounded(10.0)
        .background([0.15, 0.20, 0.30, 1.0])
        .border(1.5, [0.4, 0.6, 1.0, 1.0]);
    let overlay = zstack()
        .push(
            box_view()
                .size(120.0, 40.0)
                .background([0.2, 0.2, 0.2, 1.0]),
        )
        .push(text("Top"));
    let root = col![12.0; card, overlay];
    app.mount_and_render(root, constraints);

    let card_r = app.layout.rect(2).unwrap();
    assert_eq!((card_r.width, card_r.height), (180.0, 60.0));
    let badge_r = app.layout.rect(3).unwrap();
    assert_eq!((badge_r.x, badge_r.y), (12.0, 12.0));

    // ZStack children must overlap at the exact same origin (NOT stack vertically!).
    let back_r = app.layout.rect(5).unwrap();
    let top_r = app.layout.rect(6).unwrap();
    assert_eq!((back_r.x, back_r.y), (top_r.x, top_r.y));
    assert!(app.display_list().commands.iter().any(|c| matches!(c, astra_render::DrawCommand::RoundedBorder { width, .. } if (*width - 1.5).abs() < 1e-4)));
}

#[test]
fn subtree_clip_and_opacity_compose_through_render_tree() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 400.0,
        max_height: 300.0,
    };
    let view = container(box_view().size(40.0, 40.0).background([1.0, 0.2, 0.2, 1.0]))
        .size(100.0, 80.0)
        .clip()
        .opacity(0.5);
    app.mount_and_render(view, constraints);

    let cmds = &app.display_list().commands;
    assert!(cmds
        .iter()
        .any(|c| matches!(c, DrawCommand::PushClip { .. })));
    assert!(cmds.iter().any(|c| matches!(c, DrawCommand::PopClip)));
    assert!(cmds.iter().any(|c| matches!(
        c,
        DrawCommand::RoundedRect { color, .. } if (color.a - 0.5).abs() < 1e-3
    )));
}

#[test]
fn wrapped_ellipsis_and_mono_text_layout_and_paint() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 400.0,
        max_height: 300.0,
    };
    let view = Text::new("alpha beta gamma delta")
        .mono()
        .text_size(10.0)
        .width(56.0)
        .wrap(true)
        .max_lines(2)
        .ellipsis()
        .text_align(TextAlignMode::Center);
    app.mount_and_render(view, constraints);

    let runs: Vec<(&str, astra_render::TextWeightStyle, TextAlign)> = app
        .display_list()
        .commands
        .iter()
        .filter_map(|c| match c {
            DrawCommand::AlignedTextRun {
                text, style, align, ..
            } => Some((text.as_str(), *style, *align)),
            _ => None,
        })
        .collect();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].1, astra_render::TextWeightStyle::Mono);
    assert_eq!(runs[0].2, TextAlign::Center);
    assert!(
        runs[1].0.ends_with('…'),
        "expected ellipsis on truncated line, got {:?}",
        runs[1].0
    );
}

#[test]
fn sync_reactive_bindings_patches_one_node_without_remount() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 600.0,
        max_height: 400.0,
    };
    let count = Signal::new(&app.runtime, 1_i32);
    let view = col![8.0;
        text("Header"),
        text("Count: 1"),
        text("Footer"),
    ]
    .fill_width();
    app.mount_and_render(view, constraints);
    let clean = app.render_frame(1, constraints);
    assert_eq!(clean.nodes_repainted, 0);

    let count_r = count.clone();
    app.reactive_bindings
        .bind_label(3, move || format!("Count: {}", count_r.get()));
    // Initial poll matches existing label "Count: 1", so 0 patches applied.
    assert_eq!(app.sync_reactive_bindings(), 0);

    count.set(42);
    assert_eq!(app.sync_reactive_bindings(), 1);
    let patched = app.render_frame(1, constraints);
    assert_eq!(patched.nodes_repainted, 1);
    assert_eq!(patched.nodes_reused, 3);
    assert!(app.display_list().commands.iter().any(|c| matches!(
        c,
        DrawCommand::AlignedTextRun { text, .. } if text == "Count: 42"
    )));
    assert_eq!(app.sync_reactive_bindings(), 0);
}

#[test]
fn overlay_stack_dismisses_on_outside_click_and_escape() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 600.0,
        max_height: 400.0,
    };
    app.mount_and_render(col![8.0; button("Open").on_click_id("open")], constraints);

    let mut next_id = 100;
    let modal = OverlayEntry {
        id: "modal".into(),
        rect: astra_render::Rect::new(150.0, 100.0, 200.0, 140.0),
        dismiss_on_outside: false,
        modal_scrim: true,
        content: Text::new("Modal").into_node(&mut next_id),
    };
    let popover = OverlayEntry {
        id: "popover".into(),
        rect: astra_render::Rect::new(200.0, 120.0, 120.0, 80.0),
        dismiss_on_outside: true,
        modal_scrim: false,
        content: Text::new("Menu").into_node(&mut next_id),
    };
    app.overlays.push(modal);
    app.overlays.push(popover);
    assert_eq!(app.overlays.len(), 2);

    // Click inside popover keeps it open; click outside dismisses only popover.
    let _ = app.dispatch_event(UiEvent::PointerDown { x: 220.0, y: 140.0 });
    assert_eq!(app.overlays.len(), 2);
    let out = app.dispatch_event(UiEvent::PointerDown { x: 10.0, y: 10.0 });
    assert!(out.handled && out.needs_redraw);
    assert_eq!(app.overlays.len(), 1);

    // Modal has dismiss_on_outside = false, so outside click does not dismiss it.
    let _ = app.dispatch_event(UiEvent::PointerDown { x: 10.0, y: 10.0 });
    assert_eq!(app.overlays.len(), 1);

    // Escape dismisses the modal overlay.
    let esc = app.dispatch_event(UiEvent::KeyDown {
        key: "Escape".into(),
        mods: KeyMods::default(),
    });
    assert!(esc.handled && esc.needs_redraw);
    assert!(app.overlays.is_empty());
}

#[test]
fn image_view_grid_and_text_editor_mount_measure_paint_and_edit() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 800.0,
        max_height: 600.0,
    };
    let view = col![12.0;
        image_view(42, 100.0, 50.0).fit(ImageFit::Contain),
        grid(2, 8.0)
            .push(box_view().size(50.0, 30.0))
            .push(box_view().size(50.0, 30.0))
            .push(box_view().size(50.0, 30.0)),
        text_editor("Write code...", 320.0, 120.0),
    ];
    app.mount_and_render(view, constraints);

    assert!(app
        .display_list()
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::RoundedImage { texture_id: 42, .. })));

    // Grid children: ids 4, 5 on row 0; id 6 on row 1.
    let c0 = app.layout.rect(4).unwrap();
    let c1 = app.layout.rect(5).unwrap();
    let c2 = app.layout.rect(6).unwrap();
    assert!(c1.x > c0.x);
    assert!(c2.y > c0.y);

    // Focus TextEditor (id 7), type text, press Enter to insert newline, type more.
    let ed_r = app.layout.rect(7).unwrap();
    app.dispatch_event(UiEvent::PointerDown {
        x: ed_r.x + 12.0,
        y: ed_r.y + 12.0,
    });
    assert_eq!(app.hit_targets.focused_id(), Some(7));
    assert!(app.handle_text_event(TextInputEvent::Insert("fn main() {".into())));
    let enter = app.dispatch_event(UiEvent::KeyDown {
        key: "Enter".into(),
        mods: KeyMods::default(),
    });
    assert!(enter.handled && enter.needs_redraw);
    assert!(app.handle_text_event(TextInputEvent::Insert("}".into())));
    assert_eq!(app.text_field_value(7), Some("fn main() {\n}"));
}

#[test]
fn ellipsized_text_shrinks_and_chains_cleanly_inside_bounded_hstack() {
    use crate::prelude::*;
    let view = HStack::new(6.0)
        .align_items(CrossAlign::Center)
        .push(text("Label").font_size(12.0))
        .push_opt(Some(spacer()))
        .push_if(false, || text("hidden"))
        .push(
            text("very_long_status_value_that_must_truncate_automatically")
                .font_size(12.0)
                .max_lines(1)
                .ellipsis(),
        )
        .extend_views([text("ok").font_size(12.0)])
        .size(180.0, 24.0);

    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    app.mount_and_render(
        view,
        Constraints {
            max_width: 180.0,
            max_height: 24.0,
        },
    );
    let long_run = app
        .display_list()
        .commands
        .iter()
        .find_map(|c| match c {
            DrawCommand::AlignedTextRun { rect, text, .. } if text.starts_with("very_long") => {
                Some((rect, text))
            }
            _ => None,
        })
        .expect("ellipsized text run");
    assert!(
        long_run.0.x + long_run.0.width <= 180.5,
        "text overflowed HStack without manual max_size: {:?}",
        long_run
    );
    assert!(
        long_run.1.ends_with('…'),
        "expected automatic ellipsis truncation, got {:?}",
        long_run.1
    );
}
