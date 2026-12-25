use astra_widgets::{
    Accordion, AccordionSection, AlertDialog, Badge, CalendarDate, Checkbox, Chip, ChipKind,
    CircularProgress, ColorPickerState, ContextMenu, DatePickerState, Dialog, DragDropState,
    DropdownSelect, LazyGridState, LazyListState, MenuItem, ModalBottomSheet, NavigationDrawer,
    NavigationRail, OverlayPlacement, Popover, ProgressBar, RadioGroup, Scaffold, SegmentedControl,
    SheetDetent, Slider, SnackbarHost, SortDirection, SplitOrientation, SplitPane, Switch, TabItem,
    TabRow, TableColumn, TableState, ToastQueue, ToastSeverity, Tooltip, WidgetTree,
};

#[test]
fn toggle_and_choice_controls_behave() {
    let mut sw = Switch::new(false).label("Wi-Fi");
    assert!(sw.toggle());
    assert!(sw.on);
    let mut disabled_sw = Switch::new(false).enabled(false);
    assert!(!disabled_sw.toggle());

    let mut cb = Checkbox::new("Agree", false).indeterminate(true);
    assert!(cb.indeterminate);
    assert!(cb.toggle());
    assert!(!cb.indeterminate);

    let mut radio = RadioGroup::new(vec!["A".into(), "B".into()], Some(0));
    assert_eq!(radio.selected_label(), Some("A"));
    assert!(radio.select(1));
    assert!(!radio.select(9));
    assert_eq!(radio.selected_label(), Some("B"));

    let mut slider = Slider::new(0.32, 0.0, 1.0).steps(4);
    assert!((slider.value - 0.25).abs() < 1e-4);
    slider.set_value(0.89);
    assert!((slider.value - 1.0).abs() < 1e-4);
    assert!((slider.normalized() - 1.0).abs() < 1e-4);
}

#[test]
fn progress_chip_and_badge_indicators_behave() {
    let mut bar = ProgressBar::indeterminate();
    assert!(bar.is_indeterminate());
    bar.set_progress(1.5);
    assert_eq!(bar.progress, Some(1.0));
    let circ = CircularProgress::new(0.5).size(48.0).stroke_width(6.0);
    assert_eq!(circ.size_px, 48.0);

    let mut chip = Chip::filter("Open", false);
    assert_eq!(chip.kind, ChipKind::Filter);
    assert!(chip.toggle_selected());
    let assist = Chip::assist("Help");
    assert_eq!(assist.kind, ChipKind::Assist);
    let input = Chip::input("Rust");
    assert!(input.dismissible);

    assert_eq!(Badge::dot().display_text(), None);
    assert_eq!(Badge::count(120).display_text().as_deref(), Some("99+"));
    assert_eq!(Badge::text("NEW").display_text().as_deref(), Some("NEW"));
}

#[test]
fn selection_controls_and_view_lowering() {
    let mut seg = SegmentedControl::new(vec!["Day".into(), "Week".into()], 0);
    assert!(seg.select(1));
    assert_eq!(seg.selected_label(), Some("Week"));

    let mut dd = DropdownSelect::new(vec!["Red".into(), "Blue".into()], "Pick color");
    assert!(dd.toggle_open());
    assert!(dd.select(1));
    assert!(!dd.open);
    assert_eq!(dd.selected_label(), Some("Blue"));
    dd.clear();
    assert_eq!(dd.selected_label(), None);

    let mut tree = WidgetTree::new();
    tree.mount(Switch::new(false).label("Wi-Fi"));
    assert_eq!(tree.node_count(), 1);
}

#[test]
fn overlays_navigation_and_toast_queue() {
    let mut dialog = Dialog::new("Settings")
        .body("Update prefs")
        .dismissible(false);
    dialog.open();
    assert!(!dialog.dismiss());
    dialog.close();
    assert!(!dialog.open);

    let mut alert = AlertDialog::new("Delete?", "Cannot undo")
        .destructive(true)
        .actions("Delete", "Keep");
    alert.open();
    assert!(alert.destructive);
    assert_eq!(alert.confirm_label, "Delete");

    let mut sheet = ModalBottomSheet::new().title("Filters");
    sheet.open(SheetDetent::Half);
    sheet.set_detent(SheetDetent::Expanded);
    assert_eq!(sheet.detent, SheetDetent::Expanded);
    assert!(sheet.dismiss());

    let mut pop = Popover::new("btn", "Details").placement(OverlayPlacement::Right);
    assert!(pop.toggle());
    assert!(!pop.toggle());

    let mut tip = Tooltip::new("Save file").delay_ms(250);
    tip.show();
    assert!(tip.visible);
    tip.hide();
    assert!(!tip.visible);

    let mut menu = ContextMenu::new(vec![
        MenuItem::new("copy", "Copy").shortcut("Cmd+C"),
        MenuItem::new("paste", "Paste").enabled(false),
        MenuItem::new("del", "Delete")
            .destructive(true)
            .separator_before(true),
    ]);
    menu.open_at(10.0, 20.0);
    assert_eq!(menu.highlighted_index, Some(0));
    menu.highlight_next();
    assert_eq!(menu.highlighted_index, Some(2));
    assert_eq!(menu.select_highlighted(), Some("del"));
    assert!(!menu.open);

    let mut q = ToastQueue::new();
    q.push("A", ToastSeverity::Info, 1000);
    q.push_with_action("B", "Undo", ToastSeverity::Warning, 2000);
    assert_eq!(q.len(), 2);
    assert_eq!(q.pop().unwrap().text, "A");
    assert_eq!(q.peek().unwrap().action_label.as_deref(), Some("Undo"));

    let mut host = SnackbarHost::new();
    host.show("Saved", ToastSeverity::Success, 1000);
    host.show("Synced", ToastSeverity::Info, 1500);
    assert_eq!(host.pending_count(), 1);
    host.tick(1000);
    assert_eq!(host.current.as_ref().unwrap().text, "Synced");
    host.dismiss_current();
    assert!(host.current.is_none());
}

#[test]
fn layout_widgets_and_lazy_containers() {
    let mut scaffold = Scaffold::new()
        .top_bar("App")
        .bottom_bar("Nav")
        .floating_action("+")
        .rail_visible(true)
        .content_padding(16.0);
    scaffold.set_drawer_open(true);
    assert!(scaffold.drawer_open);

    let items = vec![
        TabItem::new("home", "Home").badge(3),
        TabItem::new("locked", "Locked").disabled(true),
        TabItem::new("settings", "Settings"),
    ];
    let mut tabs = TabRow::new(items.clone(), 0).scrollable(true);
    assert!(!tabs.select(1));
    assert!(tabs.select(2));
    assert_eq!(tabs.active_tab().unwrap().id, "settings");

    let mut rail = NavigationRail::new(items.clone(), 0);
    assert!(rail.toggle_expanded());
    assert!(rail.select(2));

    let mut drawer = NavigationDrawer::new(items, true);
    assert!(!drawer.open);
    drawer.open();
    assert!(drawer.select(2));
    assert!(!drawer.open);

    let mut acc = Accordion::new(
        vec![
            AccordionSection {
                id: "a".into(),
                title: "A".into(),
                expanded: true,
            },
            AccordionSection {
                id: "b".into(),
                title: "B".into(),
                expanded: false,
            },
        ],
        false,
    );
    acc.toggle("b");
    assert!(!acc.is_expanded("a"));
    assert!(acc.is_expanded("b"));
    acc.collapse_all();
    assert!(!acc.is_expanded("b"));

    let mut split = SplitPane::new(SplitOrientation::Horizontal, 0.5).bounds(0.2, 0.8);
    split.drag_by(500.0, 1000.0);
    assert!((split.ratio - 0.8).abs() < 1e-4);
    split.reset();
    assert!((split.ratio - 0.5).abs() < 1e-4);

    let mut list = LazyListState::new(100, 40, 2, 200).with_sticky_headers(vec![0, 10, 25]);
    list.scroll_to_index(12);
    assert_eq!(list.active_sticky_header(), Some(10));
    let r = list.visible_range();
    assert_eq!(r.start, 10);
    assert_eq!(r.end, 20);

    let mut grid = LazyGridState::new(101, 4, 50, 1, 150).with_sticky_header_rows(vec![0, 5]);
    assert_eq!(grid.row_count(), 26);
    grid.scroll_to_index(24);
    assert_eq!(grid.active_sticky_header_row(), Some(5));
    let gr = grid.visible_range();
    assert_eq!(gr.start, 20);
    assert_eq!(gr.end, 44);
}

#[test]
fn rich_controls_date_color_table_and_drag_drop() {
    let mut dp = DatePickerState::new(2024, 1).with_bounds(
        Some(CalendarDate::new(2024, 1, 10)),
        Some(CalendarDate::new(2024, 12, 31)),
    );
    assert!(CalendarDate::is_leap_year(2024));
    assert_eq!(CalendarDate::days_in_month(2024, 2), 29);
    assert!(!dp.select_date(CalendarDate::new(2024, 1, 5)));
    assert!(!dp.select_date(CalendarDate::new(2023, 2, 29)));
    assert!(dp.select_date(CalendarDate::new(2024, 2, 29)));
    dp.prev_month();
    assert_eq!((dp.visible_year, dp.visible_month), (2024, 1));
    dp.prev_month();
    assert_eq!((dp.visible_year, dp.visible_month), (2023, 12));
    dp.next_month();
    assert_eq!((dp.visible_year, dp.visible_month), (2024, 1));

    let color = ColorPickerState::from_hex("#3366CC").unwrap();
    assert_eq!(color.to_rgb(), (0x33, 0x66, 0xCC));
    assert_eq!(color.to_hex(), "#3366CC");
    let color_a = ColorPickerState::from_hex("FF000080").unwrap();
    assert_eq!(color_a.to_rgba(), (255, 0, 0, 128));
    assert!(ColorPickerState::from_hex("#GGG").is_none());

    let mut table = TableState::new(
        vec![
            TableColumn::new("name", "Name", 160.0),
            TableColumn::new("actions", "Actions", 80.0).sortable(false),
        ],
        500,
        32,
        160,
    )
    .multi_select(true);
    assert!(!table.toggle_sort(1));
    assert!(table.toggle_sort(0));
    assert_eq!(table.sort.unwrap().direction, SortDirection::Ascending);
    table.toggle_sort(0);
    assert_eq!(table.sort.unwrap().direction, SortDirection::Descending);
    table.toggle_sort(0);
    assert!(table.sort.is_none());
    assert!(table.select_row(10));
    assert!(table.select_row(12));
    assert_eq!(table.selected_rows.len(), 2);
    table.scroll_to_row(100);
    let tr = table.visible_range();
    assert_eq!(tr.start, 97);

    let mut dnd = DragDropState::new();
    let mut list = vec!["a", "b", "c", "d"];
    dnd.begin_drag("b", 1, 10.0, 20.0);
    assert!(dnd.is_dragging());
    dnd.update_pointer(10.0, 80.0, Some(3));
    let (id, from, to) = dnd.drop().unwrap();
    assert_eq!((id.as_str(), from, to), ("b", 1, 3));
    assert!(DragDropState::reorder(&mut list, from, to));
    assert_eq!(list, vec!["a", "c", "d", "b"]);
}
