#![cfg(feature = "math")]

use astra::measure::measure_view_node;
use astra::platform::SemanticsRole;
use astra::prelude::*;
use astra::render::{ColorRgba, DrawCommand};
use astra::testing::TestScene;

fn scene() -> TestScene {
    TestScene::new(Constraints {
        max_width: 500.0,
        max_height: 400.0,
    })
}

#[test]
fn math_measures_ink_and_reconciles_only_when_changed() {
    let mut scene = scene();
    let view = |source| {
        col![6.0;
            math(source).font_size(24.0).a11y_label("Formula"),
            txt!("Next"),
        ]
    };
    let source = r"\frac{x_i^2}{\sqrt{1+\beta}}";
    let first = scene.render(view(source));
    let [_, top, _, height] = first
        .get_by_role_and_label(SemanticsRole::Text, "Formula")
        .unwrap()
        .bounds
        .unwrap();
    let next_y = first.get_by_label("Next").unwrap().bounds.unwrap()[1];
    assert!(height > 48 && next_y >= top + height + 5);
    assert!(first.hit_targets.is_empty());
    let unchanged = scene.render(view(source));
    assert_eq!(unchanged.profile.layouts_recomputed, 0);
    assert_eq!(unchanged.profile.nodes_repainted, 0);
    let updated = scene.render(view("x+1"));
    assert!(!updated.reconcile.remounted);
    assert!(updated.get_by_label("Next").unwrap().bounds.unwrap()[1] < next_y);
    assert_ne!(first.display_list, updated.display_list);
}

#[test]
fn inline_and_display_modes_measure_their_own_sizes_and_padding() {
    let source = r"\sum_{i=0}^{n} i";
    let display = math(source).font_size(22.0).display().into_node(&mut 1);
    let inline = math(source).font_size(22.0).inline().into_node(&mut 1);
    let pasted = math(format!("${source}$"))
        .font_size(22.0)
        .pad(3.0)
        .into_node(&mut 1);
    let (w, h) = measure_view_node(&inline);
    assert!(measure_view_node(&display).1 > h);
    assert_eq!(measure_view_node(&pasted), (w + 6.0, h + 6.0));
}

#[test]
fn font_color_position_and_clip_are_retained_for_each_formula() {
    let view = row![8.0;
        math("x").font_size(20.0).foreground([0.4, 0.2, 0.3, 1.0]),
        math("x").font_size(28.0).foreground([0.1, 0.8, 0.4, 1.0]),
    ]
    .pad(10.0);
    let frame = scene().render(view);
    let mut clips = 0;
    let mut glyphs = Vec::new();
    for cmd in &frame.display_list.commands {
        match cmd {
            DrawCommand::GlyphRun { origin, run, color } => {
                assert!(clips > 0);
                assert_eq!(run.glyphs.len(), 1);
                glyphs.push((origin.0, run.glyphs[0], *color));
            }
            DrawCommand::PushClip { .. } => clips += 1,
            DrawCommand::PopClip => clips -= 1,
            _ => {}
        }
    }
    assert_eq!(clips, 0);
    let [(first_x, first, first_color), (second_x, second, second_color)] = glyphs.as_slice()
    else {
        panic!("expected one glyph in each formula");
    };
    assert_eq!(first.id, second.id);
    assert!(*first_x >= 10.0 && *second_x > first_x + 8.0);
    assert_eq!(second.font_size, 28.0);
    assert_eq!(
        *first_color,
        ColorRgba {
            r: 0.4,
            g: 0.2,
            b: 0.3,
            a: 1.0
        }
    );
    assert_eq!(second_color.g, 0.8);
}

#[test]
fn invalid_input_is_readable_and_can_be_fixed_in_place() {
    let mut scene = scene();
    for invalid in [r"\frac{x}", r"\unknowntoken", r"\tag{1}"] {
        assert!(math(invalid).layout().is_err());
        let bad = scene.render(math(invalid));
        assert!(bad
            .get_by_role_and_label(SemanticsRole::Text, invalid)
            .is_some());
        assert!(bad.display_list.commands.iter().any(|cmd| matches!(cmd,
            DrawCommand::AlignedTextRun { text, .. } | DrawCommand::StyledTextRun { text, .. } if text == invalid
        )));
    }
    let fixed = scene.render(math(r"\frac{x}{y}"));
    assert!(!fixed.reconcile.remounted);
    assert!(fixed
        .display_list
        .commands
        .iter()
        .any(|cmd| matches!(cmd, DrawCommand::GlyphRun { .. })));
}

#[test]
fn narrower_parent_scales_the_whole_formula_and_restores_it_on_resize() {
    let mut scene = scene();
    let expr = math(r"x = \frac{-b \pm \sqrt{b^2-4ac}}{2a}").font_size(32.0);
    let initial = scene.render(col![8.0; expr.pad(4.0), txt!("After")]);
    let y = |frame: &astra::testing::SceneSnapshot| {
        frame.get_by_label("After").unwrap().bounds.unwrap()[1]
    };
    let small = scene
        .resize(Constraints {
            max_width: 112.0,
            max_height: 400.0,
        })
        .unwrap();
    assert!(y(&small) < y(&initial));
    let mut glyph_count = 0;
    for cmd in &small.display_list.commands {
        if let DrawCommand::GlyphRun { origin, run, .. } = cmd {
            for glyph in &*run.glyphs {
                glyph_count += 1;
                assert!(glyph.x + origin.0 < 112.0 && glyph.font_size < 16.0);
            }
        }
    }
    assert!(glyph_count > 10);
    let restored = scene.resize(initial.constraints).unwrap();
    assert_eq!(restored.display_list, initial.display_list);
}

#[test]
fn explicit_tex_color_is_scoped_and_tinted_rules_keep_their_opacity() {
    let expr = math(r"\textcolor{#f00}{\frac12} + \cancel{x}").foreground([0.0, 0.0, 1.0, 0.5]);
    let frame = scene().render(expr);
    let cmds = &frame.display_list.commands;
    assert!(cmds.iter().any(
        |c| matches!(c, DrawCommand::FillRect { color, .. } if color.r == 1.0 && color.a == 0.5)
    ));
    assert!(cmds
        .iter()
        .any(|c| matches!(c, DrawCommand::Line { color, .. } if color.b == 1.0 && color.a == 0.5)));
}

#[test]
fn inline_style_updates_existing_nodes_without_remounting() {
    let mut scene = scene();
    let source = r"\sum_{i=0}^n i";
    let display = scene.render(math(source).display());
    let inline = scene.render(math(source).inline());
    assert!(!inline.reconcile.remounted);
    assert_ne!(display.display_list, inline.display_list);
    assert!(inline.profile.layouts_recomputed > 0);
    assert!(inline.semantics[0].label.contains("sum"));
}
