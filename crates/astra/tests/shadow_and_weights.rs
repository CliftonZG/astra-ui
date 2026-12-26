use astra::prelude::*;
use astra_render::{DrawCommand, TextWeightStyle};

fn mount(view: impl View) -> (AstraApp, Constraints) {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 400.0,
        max_height: 300.0,
    };
    app.mount_and_render(view, constraints);
    (app, constraints)
}

fn shadow_commands(app: &AstraApp) -> Vec<&DrawCommand> {
    app.display_list()
        .commands
        .iter()
        .filter(|command| matches!(command, DrawCommand::Shadow { .. }))
        .collect()
}

#[test]
fn shadow_paints_behind_rounded_background_with_matching_geometry() {
    let card = box_view()
        .size(180.0, 90.0)
        .rounded(14.0)
        .background([0.15, 0.18, 0.24, 1.0])
        .shadow(10.0, [0.0, 0.0, 0.0, 0.35]);
    let (app, _) = mount(card);
    let rect = app.layout.rect(1).unwrap();
    let commands = &app.display_list().commands;

    let shadow_index = commands
        .iter()
        .position(|command| matches!(command, DrawCommand::Shadow { .. }))
        .expect("shadow command");
    let background_index = commands
        .iter()
        .position(|command| matches!(command, DrawCommand::RoundedRect { .. }))
        .expect("background command");
    assert!(
        shadow_index < background_index,
        "shadow must paint behind the background"
    );

    match commands[shadow_index] {
        DrawCommand::Shadow {
            rect: r,
            radius,
            blur,
            color,
        } => {
            assert_eq!(
                (r.x, r.y, r.width, r.height),
                (rect.x, rect.y, rect.width, rect.height)
            );
            assert_eq!(radius, 14.0);
            assert_eq!(blur, 10.0);
            assert_eq!((color.r, color.g, color.b, color.a), (0.0, 0.0, 0.0, 0.35));
        }
        _ => unreachable!(),
    }
}

#[test]
fn shadow_applies_to_buttons_and_backed_text_and_clamps_color() {
    let view = col![12.0;
        button("Elevated").style(ButtonStyle::Primary).rounded(8.0).shadow(6.0, [2.0, -1.0, 0.25, 0.5]),
        text("Chip").background([0.2, 0.2, 0.2, 1.0]).rounded(6.0).shadow(4.0, [0.0, 0.0, 0.0, 0.2]),
    ];
    let (app, _) = mount(view);
    let shadows = shadow_commands(&app);
    assert_eq!(shadows.len(), 2);
    match shadows[0] {
        DrawCommand::Shadow { color, .. } => {
            assert_eq!((color.r, color.g, color.b, color.a), (1.0, 0.0, 0.25, 0.5));
        }
        _ => unreachable!(),
    }
}

#[test]
fn shadow_degrades_when_no_background_or_disabled() {
    let (no_bg, _) = mount(
        box_view()
            .size(80.0, 40.0)
            .shadow(8.0, [0.0, 0.0, 0.0, 0.4]),
    );
    assert!(
        shadow_commands(&no_bg).is_empty(),
        "no background means no shadow"
    );

    let (zero_blur, _) = mount(
        box_view()
            .size(80.0, 40.0)
            .background([0.2, 0.2, 0.2, 1.0])
            .shadow(0.0, [0.0, 0.0, 0.0, 0.4]),
    );
    assert!(shadow_commands(&zero_blur).is_empty());
    assert!(zero_blur
        .display_list()
        .commands
        .iter()
        .any(|c| matches!(c, DrawCommand::RoundedRect { .. })));

    let (negative_blur, _) = mount(
        box_view()
            .size(80.0, 40.0)
            .background([0.2, 0.2, 0.2, 1.0])
            .shadow(-4.0, [0.0, 0.0, 0.0, 0.4]),
    );
    assert!(shadow_commands(&negative_blur).is_empty());

    let (transparent, _) = mount(
        box_view()
            .size(80.0, 40.0)
            .background([0.2, 0.2, 0.2, 1.0])
            .shadow(8.0, [0.0, 0.0, 0.0, 0.0]),
    );
    assert!(shadow_commands(&transparent).is_empty());

    let (shape, _) = mount(divider().shadow(8.0, [0.0, 0.0, 0.0, 0.4]));
    assert!(
        shadow_commands(&shape).is_empty(),
        "non-box shapes ignore shadow"
    );
}

#[test]
fn shadow_changes_repaint_only_the_patched_node() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let constraints = Constraints {
        max_width: 400.0,
        max_height: 300.0,
    };
    let view = |blur: f32| {
        col![8.0;
            box_view().size(100.0, 50.0).background([0.2, 0.2, 0.2, 1.0]).shadow(blur, [0.0, 0.0, 0.0, 0.3]),
            text("Unchanged"),
        ]
    };
    app.mount_and_render(view(4.0), constraints);
    let frame = app.reconcile_and_render(view(12.0), constraints);
    assert_eq!(frame.nodes_repainted, 1);
    assert_eq!(frame.nodes_reused, 2);
    assert!(app.display_list().commands.iter().any(|command| matches!(
        command,
        DrawCommand::Shadow { blur, .. } if (*blur - 12.0).abs() < 1e-4
    )));
}

#[test]
fn font_weight_modifiers_set_expected_weights_without_manual_strings() {
    let view = col![4.0;
        Text::new("Regular").regular(),
        Text::new("Medium").medium(),
        Text::new("Semibold").semibold(),
        Text::new("Bold").bold(),
        text("Semibold via view extension").semibold(),
        text("Legacy Medium").font_weight(FontWeightMode::Medium),
    ];
    let (app, _) = mount(view);
    let weights: Vec<TextWeightStyle> = app
        .display_list()
        .commands
        .iter()
        .filter_map(|command| match command {
            DrawCommand::AlignedTextRun { style, .. } => Some(*style),
            _ => None,
        })
        .collect();
    assert_eq!(
        weights,
        vec![
            TextWeightStyle::Sans,
            TextWeightStyle::SansMedium,
            TextWeightStyle::SansSemiBold,
            TextWeightStyle::SansBold,
            TextWeightStyle::SansSemiBold,
            TextWeightStyle::SansMedium,
        ]
    );
}

#[test]
fn modifier_weights_match_manual_font_weight_nodes() {
    let mut tree = astra_widgets::WidgetTree::new();
    tree.mount(col![4.0;
        Text::new("A").medium(),
        Text::new("B").semibold(),
        Text::new("C").regular(),
        Text::new("D").bold(),
    ]);
    let expected = [
        FontWeightMode::Medium,
        FontWeightMode::SemiBold,
        FontWeightMode::Regular,
        FontWeightMode::Bold,
    ];
    let weights: Vec<FontWeightMode> = tree
        .root()
        .unwrap()
        .children
        .iter()
        .map(|child| child.modifiers.font_weight.unwrap())
        .collect();
    assert_eq!(weights, expected);
}
