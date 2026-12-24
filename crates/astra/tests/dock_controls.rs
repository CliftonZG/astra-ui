use astra::host::DeclarativeHost;
use astra::prelude::*;
use astra::text_input::TextInputEvent;
use astra_render::{DrawCommand, TextWeightStyle};
use astra_widgets::{TabItem, TabRow};

#[test]
fn named_field_keeps_selection_and_undo_when_controls_move() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let bounds = Constraints {
        max_width: 300.0,
        max_height: 32.0,
    };
    let command = || text_field("Command").field_id("command");
    app.mount_and_render(hstack(4.0).push(text("$")).push(command()), bounds);
    assert!(app.focus_field("command"));
    app.handle_text_event(TextInputEvent::Insert("echo 世界".into()));
    app.handle_text_event(TextInputEvent::MoveLeft { extend: true });

    app.mount_and_render(command(), bounds);
    assert!(
        !app.display_list().commands.iter().any(|command| {
            matches!(command, DrawCommand::AlignedTextRun { text, .. } if text == "$")
        }),
        "the old prompt must disappear in compact mode"
    );
    assert_eq!(app.field_value("command"), Some("echo 世界"));
    app.handle_text_event(TextInputEvent::Insert("!".into()));
    assert_eq!(app.field_value("command"), Some("echo 世!"));
    app.handle_text_event(TextInputEvent::Undo);
    assert_eq!(app.field_value("command"), Some("echo 世界"));
    app.handle_text_event(TextInputEvent::Undo);
    assert_eq!(app.field_value("command"), Some(""));
}

#[test]
fn declarative_host_reconciles_without_remounting_and_keeps_named_fields() {
    let mut host = DeclarativeHost::new(ThemeTokens::dark(), StyleSheet::default());
    let bounds = Constraints {
        max_width: 300.0,
        max_height: 32.0,
    };
    let command = || text_field("").field_id("command");

    host.mount(hstack(4.0).push(text("$")).push(command()), bounds);
    assert!(host.focus_field("command"));
    assert!(host.set_field_value("command", "echo retained"));

    host.reconcile(hstack(4.0).push(text("$ ")).push(command()), bounds);
    assert_eq!(host.field_value("command"), Some("echo retained"));
    assert!(!host.app().last_reconcile_stats().remounted);
}

#[test]
fn reset_clears_transient_state_before_reusing_the_app() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let bounds = Constraints {
        max_width: 300.0,
        max_height: 32.0,
    };
    app.mount_and_render(text_field("").field_id("query"), bounds);
    assert!(app.focus_field("query"));
    assert!(app.set_field_value("query", "draft"));
    app.reset(ThemeTokens::light(), StyleSheet::default());
    app.mount_and_render(text_field("").field_id("query"), bounds);
    assert_eq!(app.field_value("query"), Some(""));
    assert!(!app.handle_text_event(TextInputEvent::Insert("x".into())));
}

#[test]
fn different_field_at_same_position_starts_empty_and_unfocused() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let bounds = Constraints {
        max_width: 300.0,
        max_height: 32.0,
    };
    let field = |name: &str| text_field("").field_id(name);
    app.mount_and_render(field("query"), bounds);
    assert!(app.focus_field("query"));
    assert!(app.set_field_value("query", "draft"));
    app.reconcile_and_render(field("command"), bounds);
    assert_eq!(app.field_value("command"), Some(""));
    assert_eq!(app.field_value("query"), None);
    assert!(!app.handle_text_event(TextInputEvent::Insert("x".into())));
}

#[test]
fn strip_only_activates_enabled_tabs() {
    let tabs = TabRow::new(
        vec![
            TabItem::new("a", "A"),
            TabItem::new("b", "B").disabled(true),
        ],
        0,
    );
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let strip = tabs.strip(4.0, |item, _| text(&item.label).size(40.0, 28.0));
    app.mount_and_render(
        strip,
        Constraints {
            max_width: 100.0,
            max_height: 28.0,
        },
    );
    assert_eq!(app.pointer_click(10.0, 12.0).as_deref(), Some("a"));
    assert_eq!(app.pointer_click(60.0, 12.0), None);
}

#[test]
fn long_mono_field_keeps_caret_and_pointer_in_the_same_viewport() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let c = Constraints {
        max_width: 120.0,
        max_height: 32.0,
    };
    app.mount_and_render(
        TextField {
            placeholder: String::new(),
        }
        .mono()
        .size(120.0, 32.0),
        c,
    );
    app.pointer_click(15.0, 15.0);
    let value = "0123456789".repeat(6);
    app.handle_text_event(TextInputEvent::Insert(value.clone()));
    app.render_frame(1, c);
    assert!(app.display_list().commands.iter().any(|cmd| matches!(cmd,
        DrawCommand::AlignedTextRun { rect, style: TextWeightStyle::Mono, .. } if rect.x < 0.0)));
    app.pointer_click(107.0, 15.0);
    assert_eq!(app.text_states[&1].cursor, value.len());
}
