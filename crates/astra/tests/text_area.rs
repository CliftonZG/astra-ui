//! End-to-end tests for wrapping gutterless `TextArea` (`field_id`, multiline editing, IME,
//! 2px focus ring, zero gutter lines) and `CancelToken` / `TaskExecutor` pool re-exports.

use astra::events::KeyMods;
use astra::prelude::*;
use astra::testing::TestScene;
use astra::text_input::TextInputEvent;
use astra_platform::SemanticsRole;
use astra_render::DrawCommand;

#[test]
fn text_area_wraps_prose_without_gutter_and_retains_field_id_state() {
    let mut scene = TestScene::new(Constraints {
        max_width: 240.0,
        max_height: 120.0,
    });
    let build = || text_area("Ask AgentM anything...", 220.0, 96.0).field_id("ai_prompt");
    let snap = scene.render(build());
    assert!(snap
        .get_all_by_role(SemanticsRole::TextField)
        .iter()
        .any(|n| n.label.contains("Ask AgentM")));
    // Gutterless: no vertical hairline separator like TextEditor has.
    assert!(!snap
        .display_list
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::Hairline { .. })));

    assert!(scene.host.focus_field("ai_prompt"));
    scene.dispatch(UiEvent::Text(TextInputEvent::Insert(
        "Explain how Astra's retained render tree avoids repaints".into(),
    )));
    scene.dispatch(UiEvent::KeyDown {
        key: "Enter".into(),
        mods: KeyMods::default(),
    });
    scene.dispatch(UiEvent::Text(TextInputEvent::Insert("with examples.".into())));
    assert_eq!(
        scene.host.field_value("ai_prompt"),
        Some("Explain how Astra's retained render tree avoids repaints\nwith examples.")
    );

    let after = scene.render(build());
    let text_runs: Vec<&str> = after
        .display_list
        .commands
        .iter()
        .filter_map(|c| match c {
            DrawCommand::AlignedTextRun { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        text_runs.len() >= 3,
        "prose should wrap across multiple visual lines, got {text_runs:?}"
    );
    assert!(after
        .display_list
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::RoundedBorder { width, .. } if (*width - 2.0).abs() < 1e-4)));
}
