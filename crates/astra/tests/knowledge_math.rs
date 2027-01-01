#![cfg(feature = "knowledge")]

use astra::prelude::*;
use astra::render::DrawCommand;
use astra::testing::{SceneSnapshot, TestScene};

fn editor(mode: EditorMode) -> SceneSnapshot {
    let mut doc = BlockDoc::new("Equations");
    doc.mode = mode;
    doc.insert_block(None, BlockKind::Paragraph, r"Area $\pi r^2$ in units");
    doc.insert_block(None, BlockKind::MathDisplay, r"\frac{x^2}{\sqrt{1+y}}");
    let view = block_editor_view(
        &doc,
        &BlockEditorState::new(),
        &BlockPluginRegistry::with_defaults(),
        &ThemeTokens::dark(),
    );
    TestScene::new(Constraints {
        max_width: 600.0,
        max_height: 480.0,
    })
    .render(view)
}

#[test]
fn editor_previews_inline_and_display_math_as_equations() {
    for mode in [EditorMode::Wysiwyg, EditorMode::LivePreview] {
        let scene = editor(mode);
        assert!(scene
            .semantics
            .iter()
            .all(|n| !n.label.contains('\\') && !n.label.starts_with('∑')));
        assert!(scene.semantics.iter().any(|n| n.label.contains("pi")));
        assert!(scene.semantics.iter().any(|n| n.label.contains("root")));
        let bars = scene.display_list.commands.iter().filter(|cmd| {
            matches!(cmd, DrawCommand::FillRect { rect, .. } if rect.height <= 2.0 && rect.width > 6.0)
        });
        assert_eq!(bars.count(), 2);
    }
}

#[test]
fn source_mode_preserves_the_exact_inline_and_display_input() {
    let scene = editor(EditorMode::Source);
    assert!(scene.get_by_label(r"Area $\pi r^2$ in units").is_some());
    assert!(scene.get_by_label(r"\frac{x^2}{\sqrt{1+y}}").is_some());
}

#[test]
fn preview_does_not_replace_prefixes_of_other_commands() {
    assert_eq!(parse_math_preview(r"\leq"), MathBox::Text("≤".into()));
    assert_eq!(parse_math_preview(r"\leftarrow"), MathBox::Text("←".into()));
}

#[test]
fn inline_ranges_respect_latex_tokens_and_preserve_utf8_offsets() {
    let raw = r"β \$5, $a+\text{\$5 and $x_i$}$, \(v^2\), $$\frac12$$ and `$code$`";
    let spans = parse_inline_spans(raw);
    let math: Vec<_> = spans
        .iter()
        .filter(|span| span.mark == InlineMark::InlineMath)
        .map(|span| (span.text.as_str(), &raw[span.raw_start..span.raw_end]))
        .collect();
    assert_eq!(
        math,
        [
            (r"a+\text{\$5 and $x_i$}", r"$a+\text{\$5 and $x_i$}$"),
            ("v^2", r"\(v^2\)"),
            (r"\frac12", r"$$\frac12$$"),
        ]
    );
    assert!(parse_inline_spans("$incomplete")
        .iter()
        .all(|s| s.mark == InlineMark::Plain));
}

#[test]
fn legacy_canvas_uses_exact_layout_with_local_origins_and_nested_math() {
    use astra::render::{DisplayList, Rect};
    use astra::ui_widgets::draw_ctx::DrawCtx;
    let input = r"\frac{1}{\sqrt{1+\frac{a}{b}}}";
    let preview = parse_math_preview(input);
    let mut list = DisplayList::new();
    let mut ctx = DrawCtx::new(Rect::new(20.0, 30.0, 300.0, 180.0), &mut list, None);
    let row = MathBox::Row(vec![preview, MathBox::Text("x".into())]);
    paint_math_box(&mut ctx, &row, 3.0, 5.0, &ThemeTokens::dark());
    let rules = list
        .commands
        .iter()
        .filter(|c| matches!(c, DrawCommand::FillRect { .. }));
    assert_eq!(rules.count(), 3);
    assert!(list.commands.iter().any(|c| matches!(c,
        DrawCommand::GlyphRun { origin, .. } if origin.0 >= 23.0 && origin.1 >= 35.0
    )));
}
