use super::*;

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
