//! End-to-end tests for declarative `rich_text(...)`, `RichTextRun`, squiggles, and Markdown code pills.

use astra::prelude::*;
use astra::testing::TestScene;
use astra_platform::SemanticsRole;
use astra_render::{ColorRgba, DrawCommand, RichSpan, TextDecoration, TextWeightStyle};

#[test]
fn rich_text_emits_rich_text_run_with_semantics_and_zero_work_repeat() {
    let err = ColorRgba { r: 0.95, g: 0.25, b: 0.25, a: 1.0 };
    let kw = ColorRgba { r: 0.4, g: 0.65, b: 1.0, a: 1.0 };
    let build = || {
        rich_text("let x = broken();")
            .font_size(13.0)
            .default_style(TextWeightStyle::Mono)
            .span(RichSpan::new(0, 3).color(kw).style(TextWeightStyle::MonoBold))
            .span(RichSpan::new(8, 14).wavy_underline(err))
    };

    let mut scene = TestScene::new(Constraints { max_width: 400.0, max_height: 40.0 });
    let snap = scene.render(build());
    assert!(
        snap.get_by_role_and_label(SemanticsRole::Text, "let x = broken();").is_some(),
        "semantics label must expose plain text, not encoded metadata"
    );
    assert!(snap.display_list.commands.iter().any(|cmd| matches!(
        cmd,
        DrawCommand::RichTextRun { text, spans, .. }
            if text.as_str() == "let x = broken();"
                && spans.len() == 2
                && spans[1].decoration == TextDecoration::WavyUnderline
    )));

    let repeat = scene.render(build());
    assert_eq!(repeat.profile.nodes_repainted, 0);
    assert_eq!(repeat.profile.layouts_recomputed, 0);
}

#[test]
fn rich_text_from_styled_renders_markdown_inline_code_pills_and_links() {
    let styled = astra_text::parse_inline("Run `cargo test` and **ship** [now](https://x.io)");
    let theme = ThemeTokens::dark();
    let mut scene = TestScene::new(Constraints { max_width: 500.0, max_height: 40.0 });
    let snap = scene.render(rich_text_from_styled(&styled, &theme));
    let cmd = snap.display_list.commands.iter().find_map(|c| match c {
        DrawCommand::RichTextRun { text, spans, .. } => Some((text, spans)),
        _ => None,
    });
    let (text, spans) = cmd.expect("RichTextRun emitted");
    assert_eq!(text.as_str(), "Run cargo test and ship now");
    assert!(spans.iter().any(|s| s.background.is_some() && s.background_radius > 0.0));
    assert!(spans.iter().any(|s| s.decoration == TextDecoration::Underline));
}
