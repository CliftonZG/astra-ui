use super::*;

fn viewport() -> Constraints {
    Constraints {
        max_width: 960.0,
        max_height: 640.0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SheetDetent {
    Hidden,
    Half,
    Expanded,
}

#[test]
fn anchored_draggable_velocity_snapping_and_progress() {
    let mut state = AnchoredDraggableState::new(
        SheetDetent::Hidden,
        vec![
            (SheetDetent::Hidden, 0.0),
            (SheetDetent::Half, 200.0),
            (SheetDetent::Expanded, 500.0),
        ],
    );
    assert_eq!(state.offset, 0.0);

    // Drag halfway toward Half and check progress_between.
    let consumed = state.dispatch_raw_delta(100.0);
    assert_eq!(consumed, 100.0);
    assert!((state.progress_between(&SheetDetent::Hidden, &SheetDetent::Half) - 0.5).abs() < 1e-4);

    // Fast forward fling snaps ahead to Half even if closer to Hidden.
    state.dispatch_raw_delta(-60.0); // offset = 40.0
    assert_eq!(state.settle(600.0, 300.0), SheetDetent::Half);
    assert_eq!(state.offset, 200.0);

    // Fast forward fling from Half snaps to Expanded.
    assert_eq!(state.settle(450.0, 300.0), SheetDetent::Expanded);
    assert_eq!(state.offset, 500.0);

    // Delta past max bound clamps cleanly.
    assert_eq!(state.dispatch_raw_delta(200.0), 0.0);
    assert_eq!(state.offset, 500.0);

    // Fast backward fling snaps back to Half.
    assert_eq!(state.settle(-500.0, 300.0), SheetDetent::Half);
    assert_eq!(state.offset, 200.0);

    // Slow release snaps to nearest anchor.
    state.dispatch_raw_delta(-120.0); // offset = 80.0 (closer to 0.0 than 200.0)
    assert_eq!(state.settle(50.0, 300.0), SheetDetent::Hidden);
    assert_eq!(state.offset, 0.0);

    // Direct programmatic snap_to updates both value and offset.
    assert!(state.snap_to(SheetDetent::Expanded));
    assert_eq!(state.current_value, SheetDetent::Expanded);
    assert_eq!(state.offset, 500.0);
}

#[test]
fn pager_state_drag_fling_and_bounds_clamping() {
    let mut pager = PagerState::new(3, 0);

    // Dragging right at page 0 clamps at 0.
    pager.drag_by(120.0, 400.0);
    assert_eq!(pager.current_page, 0);
    assert_eq!(pager.offset_fraction, 0.0);

    // Drag 30% left -> slow release snaps back to page 0.
    pager.drag_by(-120.0, 400.0);
    assert!((pager.offset_fraction - 0.3).abs() < 1e-4);
    assert_eq!(pager.settle_fling(0.0), 0);
    assert_eq!(pager.offset_fraction, 0.0);

    // Drag 60% left -> slow release advances to page 1.
    pager.drag_by(-240.0, 400.0);
    assert_eq!(pager.settle_fling(0.0), 1);

    // Fast left fling advances to page 2.
    assert_eq!(pager.settle_fling(-600.0), 2);
    // Further left drag/fling clamps at last page (2).
    pager.drag_by(-200.0, 400.0);
    assert_eq!(pager.current_page, 2);
    assert_eq!(pager.offset_fraction, 0.0);
    assert_eq!(pager.settle_fling(-800.0), 2);

    // Fast right fling retreats to page 1; scroll_to_page clamps out-of-range.
    assert_eq!(pager.settle_fling(500.0), 1);
    assert_eq!(pager.scroll_to_page(99), 2);
    assert_eq!(pager.scroll_to_page(0), 0);
}

#[test]
fn swipe_to_dismiss_threshold_and_reset() {
    let mut state = SwipeToDismissState::new(100.0);
    state.on_drag(40.0);
    assert!((state.progress() - 0.4).abs() < 1e-4);
    // Sub-threshold settles back to 0.
    assert_eq!(state.settle(), DismissDirection::Settled);
    assert_eq!(state.offset, 0.0);
    assert!(!state.is_dismissed());

    // Crossing positive threshold commits StartToEnd.
    state.on_drag(115.0);
    assert_eq!(state.settle(), DismissDirection::StartToEnd);
    assert!(state.is_dismissed());
    assert_eq!(state.offset, 100.0);

    // Reset restores resting state; negative threshold commits EndToStart.
    state.reset();
    assert_eq!(state.direction, DismissDirection::Settled);
    assert_eq!(state.offset, 0.0);
    state.on_drag(-105.0);
    assert_eq!(state.settle(), DismissDirection::EndToStart);
    assert_eq!(state.offset, -100.0);
}

#[test]
fn pull_to_refresh_trigger_and_finish() {
    let mut state = PullToRefreshState::new(80.0);
    assert_eq!(state.progress(), 0.0);

    // Sub-threshold pull does not trigger refresh on release.
    state.on_pull(40.0);
    assert!((state.progress() - 0.5).abs() < 1e-4);
    assert!(!state.release());
    assert_eq!(state.pull_distance, 0.0);
    assert!(!state.refreshing);

    // Pulling past threshold triggers refresh and locks progress at 1.0.
    state.on_pull(100.0);
    assert_eq!(state.progress(), 1.0);
    assert!(state.release());
    assert!(state.refreshing);
    assert_eq!(state.pull_distance, 80.0);

    // Additional pulls while refreshing are ignored until finish_refresh.
    state.on_pull(50.0);
    assert_eq!(state.pull_distance, 80.0);

    state.finish_refresh();
    assert!(!state.refreshing);
    assert_eq!(state.pull_distance, 0.0);
    assert_eq!(state.progress(), 0.0);
}

#[test]
fn top_app_bar_scroll_behavior_collapse_math() {
    assert_eq!(TopAppBarScrollBehavior::Pinned.collapsed_fraction(0.0, 64.0), 0.0);
    assert_eq!(TopAppBarScrollBehavior::Pinned.collapsed_fraction(200.0, 64.0), 0.0);

    assert!((TopAppBarScrollBehavior::EnterAlways.collapsed_fraction(32.0, 64.0) - 0.5).abs() < 1e-4);
    assert_eq!(TopAppBarScrollBehavior::EnterAlways.collapsed_fraction(120.0, 64.0), 1.0);
    assert_eq!(TopAppBarScrollBehavior::EnterAlways.collapsed_fraction(-20.0, 64.0), 0.0);

    assert!((TopAppBarScrollBehavior::ExitUntilCollapsed.collapsed_fraction(16.0, 64.0) - 0.25).abs() < 1e-4);
    assert_eq!(TopAppBarScrollBehavior::ExitUntilCollapsed.collapsed_fraction(64.0, 64.0), 1.0);

    // Edge cases: zero max_offset or NaN inputs sanitize cleanly to 0.0.
    assert_eq!(TopAppBarScrollBehavior::EnterAlways.collapsed_fraction(50.0, 0.0), 0.0);
    assert_eq!(TopAppBarScrollBehavior::ExitUntilCollapsed.collapsed_fraction(f32::NAN, 64.0), 0.0);
}

#[test]
fn top_and_bottom_app_bars_render() {
    let theme = ThemeTokens::dark();
    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    app.mount_and_render(
        col![8.0;
            top_app_bar(
                &theme,
                "Library",
                Some(icon("menu", 18.0)),
                button("Search"),
                TopAppBarScrollBehavior::Pinned,
                24.0,
            ),
            top_app_bar(
                &theme,
                "Discover",
                None::<Icon>,
                button("Filter"),
                TopAppBarScrollBehavior::ExitUntilCollapsed,
                32.0,
            ),
            top_app_bar(
                &theme,
                "Hidden Bar",
                None::<Icon>,
                spacer(),
                TopAppBarScrollBehavior::EnterAlways,
                64.0,
            ),
            bottom_app_bar(
                &theme,
                row![8.0; icon("home", 18.0), icon("search", 18.0)],
                Some(button("New").style(ButtonStyle::Primary)),
            ),
        ],
        viewport(),
    );
    assert!(!app.display_list().commands.is_empty());
}

#[test]
fn horizontal_and_vertical_pagers_render() {
    let theme = ThemeTokens::dark();
    let h_state = PagerState::new(3, 1);
    let v_state = PagerState::new(2, 0);
    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    app.mount_and_render(
        col![12.0;
            horizontal_pager(
                &theme,
                &h_state,
                vec![text("Page 1"), text("Page 2"), text("Page 3")],
            ),
            vertical_pager(
                &theme,
                &v_state,
                vec![text("Slide A"), text("Slide B")],
            ),
        ],
        viewport(),
    );
    assert!(!app.display_list().commands.is_empty());
}

#[test]
fn swipe_to_dismiss_and_pull_to_refresh_boxes_render() {
    let theme = ThemeTokens::dark();
    let mut swipe_state = SwipeToDismissState::new(100.0);
    swipe_state.on_drag(-45.0);

    let mut refresh_state = PullToRefreshState::new(80.0);
    refresh_state.on_pull(60.0);

    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    app.mount_and_render(
        col![12.0;
            swipe_to_dismiss_box(
                &theme,
                &swipe_state,
                text("Archive"),
                text("Swipeable item"),
            ),
            pull_to_refresh_box(
                &theme,
                &refresh_state,
                col![6.0; text("Row 1"), text("Row 2")],
            ),
        ],
        viewport(),
    );
    assert!(!app.display_list().commands.is_empty());
}
