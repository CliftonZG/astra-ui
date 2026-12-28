use super::*;
use crate::{AstraApp, Constraints, StyleSheet};
use astra_render::DrawCommand;
use astra_widgets::ViewNode;
use std::cell::Cell;
use std::rc::Rc;

fn build_node(view: impl View) -> ViewNode {
    let mut next_id = 1;
    view.into_node(&mut next_id)
}

fn contains_kind(node: &ViewNode, kind: &str) -> bool {
    node.kind == kind || node.children.iter().any(|c| contains_kind(c, kind))
}

fn contains_label(node: &ViewNode, label: &str) -> bool {
    node.label.as_deref() == Some(label)
        || node.children.iter().any(|c| contains_label(c, label))
}

fn viewport() -> Constraints {
    Constraints {
        max_width: 800.0,
        max_height: 480.0,
    }
}

#[test]
fn form_container_section_and_labeled_content_compose_cleanly() {
    let theme = ThemeTokens::dark();
    let view = form_container(
        &theme,
        col![14.0;
            form_section(
                &theme,
                Some("DISPLAY"),
                Some("Changes apply immediately across all windows."),
                col![4.0;
                    labeled_content("Dark Mode", switch("Dark Mode", true)),
                    labeled_content("UI Scale", slider(1.0, 0.75, 1.5)),
                ],
            ),
            form_section(
                &theme,
                None,
                None,
                labeled_content("Version", txt!("2.4.0").muted()),
            ),
        ],
    );

    let node = build_node(view);
    assert!(contains_label(&node, "DISPLAY"));
    assert!(contains_label(
        &node,
        "Changes apply immediately across all windows."
    ));
    assert!(contains_label(&node, "Dark Mode"));
    assert!(contains_label(&node, "UI Scale"));
    assert!(contains_label(&node, "Version"));
    assert!(contains_kind(&node, "Switch"));
    assert!(contains_kind(&node, "Slider"));
    assert!(contains_kind(&node, "Spacer"));
}

#[test]
fn content_unavailable_view_renders_icon_copy_and_action() {
    let theme = ThemeTokens::light();
    let node = build_node(content_unavailable_view(
        &theme,
        "search",
        "No Results",
        "Check the spelling or try a new search.",
        button("Clear Filter").style(ButtonStyle::Primary),
    ));

    assert!(contains_kind(&node, "Icon"));
    assert!(contains_label(&node, "search"));
    assert!(contains_label(&node, "No Results"));
    assert!(contains_label(
        &node,
        "Check the spelling or try a new search."
    ));
    assert!(contains_label(&node, "Clear Filter"));
    assert!(contains_kind(&node, "Button"));
}

#[test]
fn inspector_layout_toggles_trailing_pane_and_divider() {
    let theme = ThemeTokens::dark();

    let open = build_node(inspector_layout(
        &theme,
        true,
        260.0,
        text("Canvas"),
        text("Properties"),
    ));
    assert!(contains_label(&open, "Canvas"));
    assert!(contains_label(&open, "Properties"));
    assert!(contains_kind(&open, "VDivider"));

    let closed = build_node(inspector_layout(
        &theme,
        false,
        260.0,
        text("Canvas"),
        text("Properties"),
    ));
    assert!(contains_label(&closed, "Canvas"));
    assert!(!contains_label(&closed, "Properties"));
    assert!(!contains_kind(&closed, "VDivider"));
}

#[test]
fn timeline_scheduler_enforces_cadence_and_stop() {
    let mut sec = TimelineScheduler::new(TimelineSchedule::EverySecond);
    assert!(sec.should_tick(0.0));
    assert_eq!(sec.tick_count(), 1);
    assert!(!sec.should_tick(0.5));
    assert!(!sec.should_tick(0.99));
    assert!(sec.should_tick(1.0));
    assert_eq!(sec.tick_count(), 2);
    assert!(!sec.should_tick(f32::NAN));
    assert!(!sec.should_tick(-1.0));

    sec.stop();
    assert!(sec.is_stopped());
    assert!(!sec.should_tick(5.0));
    assert_eq!(sec.tick_count(), 2);

    let mut periodic = TimelineScheduler::new(TimelineSchedule::Periodic(0.25));
    assert!(periodic.should_tick(0.0));
    assert!(!periodic.should_tick(0.1));
    assert!(periodic.should_tick(0.25));
    assert!(periodic.should_tick(0.5));
    assert_eq!(periodic.tick_count(), 3);

    let mut frame = TimelineScheduler::new(TimelineSchedule::AnimationFrame);
    assert!(frame.should_tick(0.0));
    assert!(frame.should_tick(0.016));
    assert!(frame.should_tick(0.032));
    assert_eq!(frame.tick_count(), 3);
}

#[test]
fn async_image_renders_all_three_phases() {
    let theme = ThemeTokens::dark();

    let empty = build_node(async_image(&theme, AsyncImagePhase::Empty, 160.0, 90.0));
    assert!(contains_kind(&empty, "Skeleton"));
    assert!(!contains_kind(&empty, "Image"));

    let success = build_node(async_image(
        &theme,
        AsyncImagePhase::Success {
            texture_id: 42,
            width: 320.0,
            height: 180.0,
        },
        160.0,
        90.0,
    ));
    assert!(contains_kind(&success, "Image"));
    assert!(!contains_kind(&success, "Skeleton"));

    let failure = build_node(async_image(
        &theme,
        AsyncImagePhase::Failure("404 Not Found".to_owned()),
        160.0,
        90.0,
    ));
    assert!(contains_kind(&failure, "Icon"));
    assert!(contains_label(&failure, "alert-triangle"));
    assert!(contains_label(&failure, "404 Not Found"));
    assert!(!contains_kind(&failure, "Skeleton"));
    assert!(!contains_kind(&failure, "Image"));
}

#[test]
fn control_group_groups_controls_in_themed_strip() {
    let theme = ThemeTokens::dark();
    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    app.mount_and_render(
        control_group(
            &theme,
            row![4.0;
                button("Cut"),
                button("Copy"),
                button("Paste"),
            ],
        ),
        viewport(),
    );

    let dl = app.display_list();
    assert!(dl
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::RoundedRect { .. })));
    assert!(dl
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::RoundedBorder { .. })));
}

#[test]
fn disclosure_group_toggles_content_and_fires_on_toggle() {
    let theme = ThemeTokens::dark();

    let collapsed = build_node(disclosure_group(
        &theme,
        "Advanced Options",
        false,
        || {},
        text("Hidden Details"),
    ));
    assert!(contains_label(&collapsed, "Advanced Options"));
    assert!(contains_label(&collapsed, "chevron-right"));
    assert!(!contains_label(&collapsed, "Hidden Details"));
    assert!(!contains_kind(&collapsed, "Divider"));

    let expanded = build_node(disclosure_group(
        &theme,
        "Advanced Options",
        true,
        || {},
        text("Visible Details"),
    ));
    assert!(contains_label(&expanded, "Advanced Options"));
    assert!(contains_label(&expanded, "chevron-down"));
    assert!(contains_label(&expanded, "Visible Details"));
    assert!(contains_kind(&expanded, "Divider"));

    let toggled = Rc::new(Cell::new(false));
    let toggled_clone = Rc::clone(&toggled);
    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    app.mount_and_render(
        disclosure_group(
            &theme,
            "Advanced Options",
            false,
            move || toggled_clone.set(true),
            text("Hidden Details"),
        ),
        viewport(),
    );

    let targets = app.hit_targets.targets().to_vec();
    assert!(!targets.is_empty());
    for target in &targets {
        let cx = target.rect.x + target.rect.width * 0.5;
        let cy = target.rect.y + target.rect.height * 0.5;
        if let Some(id) = app.pointer_click(cx, cy) {
            invoke_click_handler(&id);
        }
    }
    assert!(toggled.get(), "disclosure_group on_toggle callback should fire");
}
