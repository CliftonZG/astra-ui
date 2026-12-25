//! Integration tests for stick-to-bottom `LazyColumn`, single-item `ExtentCache`
//! invalidation, and interactive overlay scrollbars in `AstraApp`.

use astra::events::{KeyMods, UiEvent};
use astra::prelude::*;
use astra::render::{DisplayList, DrawCommand};
use astra::scroll::{lazy_column, ScrollView};
use astra::widgets::{ExtentCache, LazyListController, ScrollPhase, ScrollbarStyle, ScrollbarVisibility};

fn bounds(w: f32, h: f32) -> Constraints {
    Constraints {
        max_width: w,
        max_height: h,
    }
}

#[test]
fn extent_cache_single_item_update_and_invalidation_preserve_other_keys() {
    let keys: Vec<String> = (0..5).map(|i| format!("turn-{i}")).collect();
    let mut cache = ExtentCache::new(40.0, 4.0);
    cache.record_measured("turn-0", None, 60.0);
    cache.record_measured("turn-2", None, 80.0);
    cache.ensure_prefix_offsets(keys.len(), |i| keys[i].clone());
    // Offsets: 0 -> 0, 1 -> 64, 2 -> 108, 3 -> 192, 4 -> 236, end -> 276
    assert!((cache.content_extent(keys.len()) - 276.0).abs() < 0.01);

    // Growing tail item (streaming AI message) shifts only end offset in O(1).
    assert!(cache.update_item_extent(4, "turn-4", None, 120.0));
    assert!((cache.start_offset(3) - 192.0).abs() < 0.01);
    assert!((cache.start_offset(4) - 236.0).abs() < 0.01);
    assert!((cache.content_extent(keys.len()) - 356.0).abs() < 0.01);
    assert_eq!(cache.measured_extent("turn-0", None), Some(60.0));
    assert_eq!(cache.measured_extent("turn-2", None), Some(80.0));

    // Invalidating item 2 reverts ONLY item 2 to estimated_extent (40.0) without losing turn-0 or turn-4.
    assert!(cache.invalidate_index(2, "turn-2", None));
    assert_eq!(cache.measured_extent("turn-2", None), None);
    assert_eq!(cache.measured_extent("turn-0", None), Some(60.0));
    assert_eq!(cache.measured_extent("turn-4", None), Some(120.0));
    // Content shrunk by 80 - 40 = 40 -> 316.0
    assert!((cache.content_extent(keys.len()) - 316.0).abs() < 0.01);
    assert!((cache.start_offset(3) - 152.0).abs() < 0.01);
}

#[test]
fn lazy_column_stick_to_bottom_tracks_appends_and_respects_user_scroll_up() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let mut ctrl = LazyListController::new("chat_log");
    let mut messages: Vec<String> = (0..30).map(|i| format!("msg-{i}")).collect();
    let vp = bounds(320.0, 150.0);

    let build = |msgs: &[String], ctrl: &mut LazyListController| {
        lazy_column(320.0, 150.0, msgs.len(), 30.0)
            .stick_to_bottom(true)
            .items_keyed(
                ctrl,
                |i| msgs[i].clone(),
                |k| msgs.iter().position(|m| m == k),
                |i| text(msgs[i].clone()).size(300.0, 30.0),
            )
    };

    // Frame 1: starts pinned to bottom (30*30 - 150 = 750).
    app.mount_and_render(build(&messages, &mut ctrl), vp);
    assert!(ctrl.is_following_bottom());
    assert!((app.scroll_offset("chat_log").1 - 750.0).abs() < 0.5);

    // Frame 2: appending 5 streaming messages keeps viewport pinned to new bottom (35*30 - 150 = 900).
    for i in 30..35 {
        messages.push(format!("msg-{i}"));
    }
    app.sync_lazy_controller(&mut ctrl);
    app.mount_and_render(build(&messages, &mut ctrl), vp);
    assert!(ctrl.is_following_bottom());
    assert!((app.scroll_offset("chat_log").1 - 900.0).abs() < 0.5);

    // User scrolls up by 240px -> disengages auto-follow.
    assert!(app.handle_scroll(80.0, 80.0, 0.0, -240.0, ScrollPhase::Moved));
    app.sync_lazy_controller(&mut ctrl);
    assert!(!ctrl.is_following_bottom());
    let paused_y = app.scroll_offset("chat_log").1;
    assert!((paused_y - 660.0).abs() < 0.5);

    // New messages arrive while user is reading history -> offset stays steady.
    for i in 35..40 {
        messages.push(format!("msg-{i}"));
    }
    app.mount_and_render(build(&messages, &mut ctrl), vp);
    assert!(!ctrl.is_following_bottom());
    assert!((app.scroll_offset("chat_log").1 - paused_y).abs() < 0.5);

    // User jumps back to bottom -> re-engages auto-follow for future appends.
    let max_now = (messages.len() as f32 * 30.0 - 150.0).max(0.0);
    ctrl.jump_to_bottom(max_now);
    assert!(ctrl.is_following_bottom());
    messages.push("msg-40".into());
    app.mount_and_render(build(&messages, &mut ctrl), vp);
    assert!((app.scroll_offset("chat_log").1 - (41.0 * 30.0 - 150.0)).abs() < 0.5);
}

#[test]
fn interactive_scrollbar_supports_hover_thumb_drag_track_jump_and_escape_cancel() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let vp = bounds(200.0, 100.0);
    let view = ScrollView::vertical(200.0, 100.0, 500.0)
        .scroll_id("doc")
        .push(text("item-top").size(200.0, 500.0).on_click_id("clicked_row"));
    app.mount_and_render(view, vp);

    // Hover over the vertical scrollbar zone on the right edge (x = 194, y = 12).
    let hover = app.dispatch_event(UiEvent::PointerMove { x: 194.0, y: 12.0 });
    assert!(hover.needs_redraw);
    assert!(app.hovered_scrollbar().is_some());
    app.refresh(vp);
    let hovered_thumb_w = max_scrollbar_rect_width(app.display_list(), 180.0);
    assert!(
        (hovered_thumb_w - app.scrollbar_style.hover_width).abs() < 0.1,
        "expected hovered thumb width {}, got {hovered_thumb_w}",
        app.scrollbar_style.hover_width
    );

    // Press on the thumb (top of track, y = 12) and drag down by 40px.
    let down = app.dispatch_event(UiEvent::PointerDown { x: 194.0, y: 12.0 });
    assert!(down.handled);
    assert_eq!(down.action, None, "scrollbar press must swallow click on underlying row");
    assert!(app.is_dragging_scrollbar());

    let drag = app.dispatch_event(UiEvent::PointerMove { x: 194.0, y: 52.0 });
    assert!(drag.handled && drag.needs_redraw);
    let dragged_y = app.scroll_offset("doc").1;
    assert!(dragged_y > 150.0, "expected proportional drag offset > 150, got {dragged_y}");

    // Escape mid-drag cancels and restores initial offset (0.0).
    let esc = app.dispatch_event(UiEvent::KeyDown {
        key: "Escape".into(),
        mods: KeyMods::default(),
    });
    assert!(esc.handled && esc.needs_redraw);
    assert!(!app.is_dragging_scrollbar());
    assert!(app.scroll_offset("doc").1.abs() < 0.01);

    // Track click well below the thumb (y = 85) jumps near bottom without clicking underlying row.
    let jump = app.dispatch_event(UiEvent::PointerDown { x: 194.0, y: 85.0 });
    assert!(jump.handled);
    assert_eq!(jump.action, None);
    let jumped_y = app.scroll_offset("doc").1;
    assert!(jumped_y > 300.0, "expected track jump near bottom (> 300), got {jumped_y}");

    let up = app.dispatch_event(UiEvent::PointerUp);
    assert!(up.handled && up.needs_redraw);
    assert!(!app.is_dragging_scrollbar());
}

#[test]
fn when_scrolling_scrollbar_fades_and_stops_requesting_wakeups_when_idle() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    app.set_scrollbar_style(ScrollbarStyle {
        visibility: ScrollbarVisibility::WhenScrolling,
        fade_delay_secs: 1.0,
        ..ScrollbarStyle::default()
    });
    let vp = bounds(200.0, 100.0);
    app.mount_and_render(
        ScrollView::vertical(200.0, 100.0, 400.0)
            .scroll_id("feed")
            .push(text("body").size(200.0, 400.0)),
        vp,
    );

    // Idle before any activity: zero scrollbar thumbs painted, zero wakeups.
    assert_eq!(app.next_scrollbar_wakeup_secs(), None);
    assert_eq!(count_right_edge_rects(app.display_list(), 180.0), 0);

    // Scroll at t = 10.0s -> thumb appears and schedules fade wakeup at ~1.0s.
    app.advance_clock(10.0);
    assert!(app.handle_scroll(50.0, 50.0, 0.0, 40.0, ScrollPhase::Moved));
    app.refresh(vp);
    assert!(count_right_edge_rects(app.display_list(), 180.0) >= 2);
    assert!(app.next_scrollbar_wakeup_secs().is_some());

    // Advance past delay + fade out (10.0 + 1.0 + 0.35) -> fully hidden and idle wakeup is None.
    let next = app.advance_clock(11.35);
    assert_eq!(next, None);
    app.refresh(vp);
    assert_eq!(count_right_edge_rects(app.display_list(), 180.0), 0);
}

fn max_scrollbar_rect_width(dl: &DisplayList, min_x: f32) -> f32 {
    dl.commands
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCommand::RoundedRect { rect, .. } if rect.x >= min_x => Some(rect.width),
            _ => None,
        })
        .fold(0.0_f32, f32::max)
}

fn count_right_edge_rects(dl: &DisplayList, min_x: f32) -> usize {
    dl.commands
        .iter()
        .filter(|cmd| matches!(cmd, DrawCommand::RoundedRect { rect, .. } if rect.x >= min_x))
        .count()
}
