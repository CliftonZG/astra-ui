use crate::events::{KeyMods, UiEvent};
use crate::ui_widgets::extra_ui::filter_chip;
use crate::{AstraApp, Constraints, StyleSheet, ThemeTokens};
use astra_widgets::{RadioGroup, SegmentedControl, TabItem, TabRow, VStack, View};

#[test]
fn segmented_radio_tab_and_chip_respond_to_clicks_and_keyboard() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let mut next_id = 1;
    let tree = VStack::new(8.0)
        .push(SegmentedControl::new(
            vec!["Day".into(), "Week".into(), "Month".into()],
            0,
        ))
        .push(RadioGroup::new(
            vec!["Alpha".into(), "Beta".into(), "Gamma".into()],
            Some(0),
        ))
        .push(TabRow::new(
            vec![TabItem::new("a", "Overview"), TabItem::new("b", "Logs")],
            0,
        ))
        .push(filter_chip("Active", false));
    app.mount_view_node(
        tree.into_node(&mut next_id),
        Constraints {
            max_width: 400.0,
            max_height: 400.0,
        },
    );

    let ids: Vec<(u64, String)> = app
        .nodes
        .iter()
        .map(|(id, n)| (*id, n.kind.to_string()))
        .collect();
    let find = |kind: &str| ids.iter().find(|(_, k)| k == kind).unwrap().0;

    let seg_id = find("SegmentedControl");
    let seg_r = app.layout.rect(seg_id).unwrap();
    // Click rightmost segment ("Month", index 2)
    let out = app.dispatch_event(UiEvent::PointerDown {
        x: seg_r.x + seg_r.width * 0.85,
        y: seg_r.y + seg_r.height * 0.5,
    });
    assert_eq!(
        out.action.as_deref(),
        Some(format!("segmented:{seg_id}:2").as_str())
    );
    let (sel, _) = SegmentedControl::decode_label(
        app.nodes.get(&seg_id).unwrap().label.as_deref().unwrap(),
    );
    assert_eq!(sel, 2);
    // ArrowRight wraps from 2 -> 0
    let kout = app.dispatch_event(UiEvent::KeyDown {
        key: "ArrowRight".into(),
        mods: KeyMods::default(),
    });
    assert_eq!(
        kout.action.as_deref(),
        Some(format!("segmented:{seg_id}:0").as_str())
    );

    let radio_id = find("RadioGroup");
    let radio_r = app.layout.rect(radio_id).unwrap();
    let rout = app.dispatch_event(UiEvent::PointerDown {
        x: radio_r.x + 20.0,
        y: radio_r.y + radio_r.height * 0.85,
    });
    assert_eq!(
        rout.action.as_deref(),
        Some(format!("radio:{radio_id}:2").as_str())
    );
    let kout = app.dispatch_event(UiEvent::KeyDown {
        key: "ArrowUp".into(),
        mods: KeyMods::default(),
    });
    assert_eq!(
        kout.action.as_deref(),
        Some(format!("radio:{radio_id}:1").as_str())
    );

    let tab_id = find("TabRow");
    let tab_r = app.layout.rect(tab_id).unwrap();
    let tout = app.dispatch_event(UiEvent::PointerDown {
        x: tab_r.x + tab_r.width * 0.75,
        y: tab_r.y + tab_r.height * 0.5,
    });
    assert_eq!(
        tout.action.as_deref(),
        Some(format!("tab:{tab_id}:1").as_str())
    );

    let chip_id = find("Chip");
    let chip_r = app.layout.rect(chip_id).unwrap();
    app.dispatch_event(UiEvent::PointerDown {
        x: chip_r.x + chip_r.width * 0.5,
        y: chip_r.y + chip_r.height * 0.5,
    });
    assert_eq!(
        app.nodes.get(&chip_id).unwrap().modifiers.selected,
        Some(true)
    );
    app.dispatch_event(UiEvent::KeyDown {
        key: "Space".into(),
        mods: KeyMods::default(),
    });
    assert_eq!(
        app.nodes.get(&chip_id).unwrap().modifiers.selected,
        Some(false)
    );
}

#[test]
fn spinbox_knob_drag_value_and_range_slider_update_state_and_cursors() {
    use crate::ui_widgets::extra_ui::{drag_value, knob, range_slider, spinbox};
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let mut next_id = 1;
    let tree = VStack::new(8.0)
        .push(spinbox(10.0, 0.0, 20.0, 1.0))
        .push(knob(50.0, 0.0, 100.0))
        .push(drag_value(4.0, 0.0, 10.0, 1.0))
        .push(range_slider(0.2, 0.8, 0.0, 1.0));
    app.mount_view_node(
        tree.into_node(&mut next_id),
        Constraints {
            max_width: 400.0,
            max_height: 400.0,
        },
    );
    let ids: Vec<(u64, String)> = app
        .nodes
        .iter()
        .map(|(id, n)| (*id, n.kind.to_string()))
        .collect();
    let find = |kind: &str| ids.iter().find(|(_, k)| k == kind).unwrap().0;

    let spin_id = find("Spinbox");
    let sr = app.layout.rect(spin_id).unwrap();
    assert_eq!(app.cursor_at(sr.x + 5.0, sr.y + 5.0), Some("pointer"));
    let out = app.dispatch_event(UiEvent::PointerDown {
        x: sr.x + sr.width - 4.0,
        y: sr.y + sr.height * 0.5,
    });
    assert_eq!(
        out.action.as_deref(),
        Some(format!("spinbox:{spin_id}:11").as_str())
    );
    app.dispatch_event(UiEvent::KeyDown {
        key: "ArrowDown".into(),
        mods: KeyMods::default(),
    });
    let (sv, _, _, _) = astra_widgets::Spinbox::decode_label(
        app.nodes.get(&spin_id).unwrap().label.as_deref().unwrap(),
    );
    assert_eq!(astra_widgets::Spinbox::format_value(sv), "10");
    app.dispatch_event(UiEvent::KeyDown {
        key: "End".into(),
        mods: KeyMods::default(),
    });
    let (sv_max, _, _, _) = astra_widgets::Spinbox::decode_label(
        app.nodes.get(&spin_id).unwrap().label.as_deref().unwrap(),
    );
    assert_eq!(astra_widgets::Spinbox::format_value(sv_max), "20");

    let knob_id = find("Knob");
    let kr = app.layout.rect(knob_id).unwrap();
    assert_eq!(app.cursor_at(kr.x + 10.0, kr.y + 10.0), Some("grab"));
    app.dispatch_event(UiEvent::PointerDown {
        x: kr.x + kr.width * 0.5,
        y: kr.y + kr.height * 0.5,
    });
    let kout = app.dispatch_event(UiEvent::KeyDown {
        key: "ArrowUp".into(),
        mods: KeyMods::default(),
    });
    assert_eq!(
        kout.action.as_deref(),
        Some(format!("knob:{knob_id}:0.55").as_str())
    );

    let range_id = find("RangeSlider");
    let rr = app.layout.rect(range_id).unwrap();
    let rout = app.dispatch_event(UiEvent::PointerDown {
        x: rr.x + rr.width * 0.1,
        y: rr.y + rr.height * 0.5,
    });
    assert_eq!(
        rout.action.as_deref(),
        Some(format!("range:{range_id}:0.10..0.80").as_str())
    );
}

#[test]
fn drag_scrubbing_updates_range_slider_knob_and_drag_value() {
    use crate::ui_widgets::extra_ui::{drag_value, knob, range_slider};
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let mut next_id = 1;
    let tree = VStack::new(8.0)
        .push(range_slider(0.2, 0.8, 0.0, 1.0))
        .push(knob(50.0, 0.0, 100.0))
        .push(drag_value(10.0, 0.0, 100.0, 1.0));
    app.mount_view_node(
        tree.into_node(&mut next_id),
        Constraints {
            max_width: 400.0,
            max_height: 400.0,
        },
    );
    let ids: Vec<(u64, String)> = app
        .nodes
        .iter()
        .map(|(id, n)| (*id, n.kind.to_string()))
        .collect();
    let find = |kind: &str| ids.iter().find(|(_, k)| k == kind).unwrap().0;

    // Scrub Knob upward by 40px -> +0.20 (0.50 -> 0.70)
    let knob_id = find("Knob");
    let kr = app.layout.rect(knob_id).unwrap();
    let cy = kr.y + kr.height * 0.5;
    app.dispatch_event(UiEvent::PointerDown {
        x: kr.x + kr.width * 0.5,
        y: cy,
    });
    let mv = app.dispatch_event(UiEvent::PointerMove {
        x: kr.x + kr.width * 0.5,
        y: cy - 40.0,
    });
    assert_eq!(
        mv.action.as_deref(),
        Some(format!("knob:{knob_id}:0.70").as_str())
    );
    app.dispatch_event(UiEvent::PointerUp);

    // Scrub DragValue right by 20px -> +5 (speed 1.0 * 0.25 = 0.25/px)
    let dv_id = find("DragValue");
    let dr = app.layout.rect(dv_id).unwrap();
    app.dispatch_event(UiEvent::PointerDown {
        x: dr.x + dr.width * 0.5,
        y: dr.y + dr.height * 0.5,
    });
    let mv = app.dispatch_event(UiEvent::PointerMove {
        x: dr.x + dr.width * 0.5 + 20.0,
        y: dr.y + dr.height * 0.5,
    });
    assert_eq!(
        mv.action.as_deref(),
        Some(format!("drag_value:{dv_id}:15").as_str())
    );
    app.dispatch_event(UiEvent::PointerUp);

    // Drag RangeSlider upper thumb from 0.8 to ~0.9
    let rs_id = find("RangeSlider");
    let rr = app.layout.rect(rs_id).unwrap();
    app.dispatch_event(UiEvent::PointerDown {
        x: rr.x + rr.width * 0.8,
        y: rr.y + rr.height * 0.5,
    });
    let mv = app.dispatch_event(UiEvent::PointerMove {
        x: rr.x + rr.width * 0.9,
        y: rr.y + rr.height * 0.5,
    });
    assert_eq!(
        mv.action.as_deref(),
        Some(format!("range:{rs_id}:0.20..0.90").as_str())
    );
    app.dispatch_event(UiEvent::PointerUp);

    // Escape cancels an active Knob drag and restores the pre-drag value (0.70).
    app.dispatch_event(UiEvent::PointerDown {
        x: kr.x + kr.width * 0.5,
        y: cy,
    });
    app.dispatch_event(UiEvent::PointerMove {
        x: kr.x + kr.width * 0.5,
        y: cy - 60.0,
    });
    assert_eq!(
        app.nodes.get(&knob_id).unwrap().label.as_deref(),
        Some("1.0000")
    );
    let esc = app.dispatch_event(UiEvent::KeyDown {
        key: "Escape".into(),
        mods: KeyMods::default(),
    });
    assert!(esc.handled && esc.needs_redraw);
    assert_eq!(
        app.nodes.get(&knob_id).unwrap().label.as_deref(),
        Some("0.7000")
    );
}

#[test]
fn dropdown_select_opens_picks_option_from_popup_and_closes() {
    use crate::ui_widgets::extra_ui::dropdown_select;
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let mut next_id = 1;
    let tree =
        VStack::new(8.0).push(dropdown_select(["Low", "Medium", "High"], Some(0), "Level"));
    app.mount_view_node(
        tree.into_node(&mut next_id),
        Constraints {
            max_width: 400.0,
            max_height: 400.0,
        },
    );
    let dd_id = *app
        .nodes
        .iter()
        .find(|(_, n)| n.kind == "DropdownSelect")
        .unwrap()
        .0;
    let dr = app.layout.rect(dd_id).unwrap();

    // Click trigger to open popup.
    let open_out = app.dispatch_event(UiEvent::PointerDown {
        x: dr.x + dr.width * 0.5,
        y: dr.y + dr.height * 0.5,
    });
    assert_eq!(
        open_out.action.as_deref(),
        Some(format!("dropdown:{dd_id}:open").as_str())
    );

    // Verify clicking option 2 ("High") inside the open popup selects index 2 and closes it.
    let row_h = (dr.height - 4.0).clamp(24.0, 30.0);
    let opt2_y = dr.y + dr.height + 8.0 + row_h * 2.5;
    let pick_out = app.dispatch_event(UiEvent::PointerDown {
        x: dr.x + dr.width * 0.5,
        y: opt2_y,
    });
    assert_eq!(
        pick_out.action.as_deref(),
        Some(format!("dropdown:{dd_id}:2").as_str())
    );
    let (open, sel, _, _) = astra_widgets::DropdownSelect::decode_label(
        app.nodes.get(&dd_id).unwrap().label.as_deref().unwrap(),
    );
    assert!(!open);
    assert_eq!(sel, Some(2));
}
