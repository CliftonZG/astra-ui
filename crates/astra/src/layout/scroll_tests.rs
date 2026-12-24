use crate::host::DeclarativeHost;
use crate::prelude::*;
use astra_widgets::ScrollPhase;
use astra_render::DrawCommand;

#[test]
fn nested_scrollers_follow_the_gesture_axis_and_retain_only_opted_in_offsets() {
    let mut host = DeclarativeHost::default();
    host.retain_scroll("rows");
    let bounds = Constraints {
        max_width: 160.,
        max_height: 50.,
    };
    let view = || {
        ScrollView::vertical(160., 50., 200.)
            .scroll_id("rows")
            .push(
                ScrollView::horizontal(160., 200., 400.)
                    .scroll_id("columns")
                    .push(text("contents").size(400., 200.)),
            )
    };
    host.mount(view(), bounds);
    assert!(host.handle_scroll(10., 10., 1., 30., ScrollPhase::Started));
    assert!(host.handle_scroll(10., 10., 18., 5., ScrollPhase::Moved));
    host.handle_scroll(10., 10., 0., 0., ScrollPhase::Ended);
    assert_eq!(host.scroll_state("rows").unwrap().offset_y, 35.);
    assert_eq!(host.scroll_state("columns").unwrap().offset_x, 0.);
    assert!(host.handle_scroll(10., 10., 40., 0., ScrollPhase::Moved));
    assert_eq!(host.scroll_state("columns").unwrap().offset_x, 40.);
    host.mount(text("detail"), bounds);
    host.mount(view(), bounds);
    assert_eq!(host.scroll_state("rows").unwrap().offset_y, 35.);
    assert_eq!(host.scroll_state("columns").unwrap().offset_x, 0.);
}

fn content() -> impl View {
    ScrollView::vertical(160., 50., 120.)
        .push(text("first").size(160., 40.).on_click_id("first"))
        .push(text("second").size(160., 40.).on_click_id("second"))
        .push(text("third").size(160., 40.).on_click_id("third"))
}

#[test]
fn scroll_moves_children_and_clips_their_click_targets() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let bounds = Constraints {
        max_width: 160.,
        max_height: 50.,
    };
    app.mount_and_render(content(), bounds);
    assert_eq!(app.pointer_click(10., 10.), Some("first".into()));
    assert!(app.handle_scroll(10., 10., 0., 40., ScrollPhase::Moved));
    app.refresh(bounds);
    assert_eq!(app.pointer_click(10., 10.), Some("second".into()));
    assert_eq!(
        app.pointer_click(10., 70.),
        None,
        "offscreen rows must not be clickable"
    );
    assert!(app.display_list().commands.iter().any(|cmd| matches!(cmd,
        DrawCommand::AlignedTextRun { text, rect, .. } if text == "second" && rect.y < 20.
    ) || matches!(cmd, DrawCommand::StyledTextRun { text, origin, .. } if text == "second" && origin.1 < 40.)));
}

#[test]
fn named_scroll_state_survives_topology_remount_and_clamps_to_new_content() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let bounds = Constraints {
        max_width: 160.,
        max_height: 50.,
    };
    app.mount_and_render(
        ScrollView::vertical(160., 50., 200.)
            .scroll_id("tasks")
            .push(text("row").size(160., 200.)),
        bounds,
    );
    assert!(app.handle_scroll(10., 10., 0., 80., ScrollPhase::Moved));
    assert_eq!(app.scroll_state("tasks").unwrap().offset_y, 80.);
    app.mount_and_render(
        ScrollView::vertical(160., 50., 200.)
            .scroll_id("tasks")
            .push(text("row").size(160., 200.))
            .push(text("new row").size(160., 30.)),
        bounds,
    );
    assert_eq!(app.scroll_state("tasks").unwrap().offset_y, 80.);
    app.mount_and_render(
        ScrollView::vertical(160., 50., 20.)
            .scroll_id("tasks")
            .push(text("short").size(160., 20.)),
        bounds,
    );
    assert_eq!(app.scroll_state("tasks").unwrap().offset_y, 0.);
}
