use astra::overlays::OverlayEntry;
use astra::prelude::*;
use astra::render::{ColorRgba, DrawCommand, Rect};
use astra::widgets::{ContextMenu, MenuItem};

const BOUNDS: Constraints = Constraints {
    max_width: 480.,
    max_height: 320.,
};

fn app() -> AstraApp {
    AstraApp::new(ThemeTokens::dark(), StyleSheet::default())
}

fn lines(app: &AstraApp) -> Vec<(Rect, &str)> {
    app.display_list()
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCommand::AlignedTextRun { rect, text, .. } => Some((*rect, text.as_str())),
            _ => None,
        })
        .collect()
}

#[test]
fn closing_the_last_overlay_restores_the_base_frame() {
    let mut app = app();
    app.mount_and_render(text("Workspace"), BOUNDS);
    let base = app.display_list().clone();
    let menu = ContextMenu::new(vec![MenuItem::new("rename", "Rename")]);
    app.overlays.push(OverlayEntry::context_menu(
        "menu",
        (80., 80.),
        Rect::new(0., 0., 480., 320.),
        &menu,
    ));
    app.refresh(BOUNDS);
    assert_ne!(&base, app.display_list());
    app.dispatch_event(UiEvent::KeyDown {
        key: "Escape".into(),
        mods: Default::default(),
    });
    app.refresh(BOUNDS);
    assert_eq!(&base, app.display_list());
}

#[test]
fn viewport_growth_paints_previously_culled_nodes() {
    let mut app = app();
    let view =
        || col![0.; text("Top").size(120., 100.), text("Below").size(120., 32.)].size(160., 200.);
    app.mount_and_render(
        view(),
        Constraints {
            max_height: 60.,
            ..BOUNDS
        },
    );
    assert_eq!(lines(&app).len(), 1);
    app.refresh(BOUNDS);
    assert_eq!(lines(&app).len(), 2);
    assert_eq!(app.last_damage_rect(), Some(Rect::new(0., 0., 480., 320.)));
    assert_eq!(app.refresh(BOUNDS).unwrap().nodes_repainted, 0);
}

#[test]
fn wrapped_dialog_positions_following_controls_below_the_text() {
    let mut app = app();
    app.mount_and_render(spacer(), BOUNDS);
    app.overlays.push(OverlayEntry::dialog(
        "details",
        Rect::new(0., 0., 480., 320.),
        (170., 270.),
        &astra::widgets::Dialog::new("Details"),
        col![0.; text("alpha beta gamma delta epsilon zeta").fill_width(), text("Next")]
            .width(118.),
    ));
    app.refresh(BOUNDS);
    let runs = lines(&app);
    let next = runs.iter().find(|(_, s)| *s == "Next").unwrap().0;
    let last = runs.iter().find(|(_, s)| s.ends_with("zeta")).unwrap().0;
    assert!(last.y + last.height <= next.y + 0.1);
}

#[test]
fn replacing_a_painter_invalidates_its_canvas() {
    let mut app = app();
    let view = |red| {
        canvas_view("chart", 100., 32., move |rect, list| {
            list.push(DrawCommand::FillRect {
                rect,
                color: ColorRgba {
                    r: red,
                    g: 0.,
                    b: 0.,
                    a: 1.,
                },
            });
        })
    };
    app.reconcile_and_render(view(0.), BOUNDS);
    let before = app.display_list().clone();
    app.reconcile_and_render(view(1.), BOUNDS);
    assert_ne!(&before, app.display_list());
}

#[test]
fn host_painter_replacement_repaints_without_a_new_view() {
    let mut app = app();
    app.mount_and_render(astra::widgets::Canvas::new("plot", 100., 28.), BOUNDS);
    app.register_canvas_painter("plot", |rect, list| {
        list.push(DrawCommand::FillRect {
            rect,
            color: ColorRgba {
                r: 0.,
                g: 0.,
                b: 1.,
                a: 1.,
            },
        });
    });
    assert_eq!(app.refresh(BOUNDS).unwrap().nodes_repainted, 1);
    assert_eq!(app.refresh(BOUNDS).unwrap().nodes_repainted, 0);
}

#[test]
fn control_state_tracks_reconciliation_and_removal() {
    let (mut retained, mut fresh) = (app(), app());
    let tabs = |index| segmented_control(["first", "second"], index).key("tabs");
    retained.reconcile_and_render(tabs(0), BOUNDS);
    retained.reconcile_and_render(tabs(1), BOUNDS);
    fresh.mount_and_render(tabs(1), BOUNDS);
    assert_eq!(retained.control_state(1), fresh.control_state(1));
    retained.reconcile_and_render(text("Done").key("done"), BOUNDS);
    assert!(retained.control_state(1).is_none());
}

#[test]
fn focus_policy_changes_refresh_hit_targets() {
    let mut app = app();
    let build = |preserve| button("Key").preserve_focus(preserve).on_click_id("type");
    app.reconcile_and_render(build(false), BOUNDS);
    app.reconcile_and_render(build(true), BOUNDS);
    app.dispatch_event(UiEvent::KeyDown {
        key: "Tab".into(),
        mods: Default::default(),
    });
    assert_eq!(app.hit_targets.focused_id(), None);
}

#[test]
fn bounded_text_wraps_and_truncates_by_default() {
    let mut app = app();
    let label = || text("alpha beta gamma delta").width(65.);
    app.mount_and_render(label(), BOUNDS);
    assert!(lines(&app).len() > 1);
    app.reconcile_and_render(label().max_lines(1), BOUNDS);
    assert_eq!(lines(&app).len(), 1);
    assert!(lines(&app)[0].1.ends_with('…'));
    app.reconcile_and_render(label().wrap(false).ellipsis(), BOUNDS);
    assert_eq!(lines(&app).len(), 1);
    assert!(lines(&app)[0].1.ends_with('…'));
    app.reconcile_and_render(label().wrap(false), BOUNDS);
    assert_eq!(lines(&app)[0].1, "alpha beta gamma delta");
}

#[test]
fn intrinsic_text_padding_is_counted_once_at_any_line_limit() {
    let mut app = app();
    let view = |padding, limit| text("Label").pad(padding).max_lines(limit);
    for limit in [1, 3] {
        app.reconcile_and_render(view(0., limit), BOUNDS);
        let plain = app.layout.rect(1).unwrap();
        app.reconcile_and_render(view(6., limit), BOUNDS);
        let padded = app.layout.rect(1).unwrap();
        assert!((padded.width - plain.width - 12.).abs() < 0.01);
        assert!((padded.height - plain.height - 12.).abs() < 0.01);
    }
}

#[test]
fn parent_width_determines_wrapped_label_height() {
    let mut app = app();
    let build = |width| {
        col![0.;
            text("alpha beta gamma delta").wrap(true).fill_width(), text("Next"),
        ]
        .width(width)
    };
    for width in [65., 360., 80.] {
        app.reconcile_and_render(build(width), BOUNDS);
        let runs = lines(&app);
        let ((next, label), previous) = runs.split_last().unwrap();
        assert_eq!(*label, "Next");
        assert!(previous.iter().all(|(r, _)| r.y + r.height <= next.y + 0.1));
        assert_eq!(
            app.reconcile_and_render(build(width), BOUNDS)
                .layouts_recomputed,
            0
        );
    }
}

#[test]
fn clipped_overlay_actions_cannot_be_pressed_outside_their_row() {
    let mut app = app();
    app.mount_and_render(spacer(), BOUNDS);
    let row = row![0.;
        button("A").size(75., 30.),
        button("B").size(75., 30.).on_click_id("second"),
    ]
    .size(100., 30.);
    app.overlays.push(OverlayEntry {
        id: "toolbar".into(),
        rect: Rect::new(10., 10., 180., 48.),
        dismiss_on_outside: true,
        modal_scrim: false,
        content: row.into_node(&mut 1),
    });
    app.refresh(BOUNDS);
    let press = |x| UiEvent::PointerDown { x, y: 25. };
    assert_eq!(
        app.dispatch_event(press(98.)).action.as_deref(),
        Some("second")
    );
    assert_eq!(app.dispatch_event(press(135.)).action, None);
}

#[test]
fn overflowing_children_cannot_be_activated_outside_the_row() {
    let mut app = app();
    let row = row![0.; button("A").size(75., 30.), button("B").size(75., 30.)].size(100., 30.);
    app.mount_and_render(row, BOUNDS);
    assert!(app.hit_targets.hit_test(125., 15.).is_none());
}
