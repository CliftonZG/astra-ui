#![forbid(unsafe_code)]

//! Opt-in high-level layout and page pattern builders built on [`ThemeTokens`] and
//! [`crate::ui_widgets::kit`].
//!
//! These composable helpers eliminate repetitive scaffolding when building studio
//! dashboards, editorial landing pages, settings screens, KPI strips, and empty states.

use crate::prelude::*;
use crate::ui_widgets::kit;

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a.clamp(0.0, 1.0))
}

/// Full desktop/web application shell combining a fixed-width sidebar, a vertical hairline
/// divider, a padded main workspace, and a bottom status bar in a single call.
#[must_use]
pub fn dashboard_shell(
    theme: &ThemeTokens,
    sidebar_width: f32,
    sidebar_content: impl View,
    main_content: impl View,
    status_bar: impl View,
) -> impl View {
    let sidebar = container(sidebar_content)
        .width(sidebar_width.max(0.0))
        .pad(12.0)
        .background(with_alpha(theme.surface, 0.72))
        .fill_height();

    let workspace = container(main_content)
        .pad(20.0)
        .flex_grow(1.0)
        .fill_height();

    let body = row![0.0;
        sidebar,
        vertical_divider(),
        workspace,
    ]
    .fill_width()
    .flex_grow(1.0);

    let footer = container(status_bar)
        .pad_xy(14.0, 6.0)
        .background(with_alpha(theme.surface, 0.88))
        .fill_width();

    container(
        col![0.0;
            body,
            divider(),
            footer,
        ]
        .fill_max_size(),
    )
    .background(theme.background)
    .fill_max_size()
}

/// Two-column editorial / Split Studio hero banner with a status badge, bold headline,
/// muted subtitle, and CTA slot on the left, paired with a framed visual/3D/media pane
/// on the right.
#[must_use]
pub fn split_hero(
    theme: &ThemeTokens,
    badge_text: &str,
    title: &str,
    subtitle: &str,
    actions: impl View,
    visual_pane: impl View,
) -> impl View {
    let copy_col = col![12.0;
        if !badge_text.is_empty() {
            kit::status_badge(theme, badge_text, theme.accent)
        },
        text(title).font_size(28.0).bold().letter_spacing(-0.6),
        if !subtitle.is_empty() {
            text(subtitle).font_size(14.0).muted().line_height(20.0)
        },
        container(actions).pad_edges(6.0, 0.0, 0.0, 0.0),
    ]
    .flex_grow(1.0);

    let media_col = container(visual_pane)
        .pad(12.0)
        .rounded(theme.radius_md())
        .background(with_alpha(theme.background, 0.55))
        .border(1.0, theme.border())
        .flex_grow(1.0);

    kit::hero_banner(
        theme,
        row![24.0;
            copy_col,
            media_col,
        ]
        .align_items(CrossAlign::Center)
        .fill_width(),
    )
}

/// Consistent page or section header row with a bold title, optional muted subtitle,
/// and a right-aligned action or badge slot.
#[must_use]
pub fn section_header(title: &str, subtitle: &str, trailing: impl View + 'static) -> impl View {
    let heading = col![2.0;
        text(title).font_size(18.0).bold(),
        if !subtitle.is_empty() {
            text(subtitle).font_size(12.0).muted()
        },
    ];

    row![12.0;
        heading,
        spacer(),
        trailing,
    ]
    .align_items(CrossAlign::Center)
    .fill_width()
}

/// Horizontal settings item with a label and muted caption on the left and a control
/// (switch, slider, button, dropdown, etc.) aligned on the right.
#[must_use]
pub fn settings_row(label: &str, description: &str, control: impl View + 'static) -> impl View {
    let info = col![2.0;
        text(label).font_size(13.0).semibold(),
        if !description.is_empty() {
            text(description).font_size(11.0).muted()
        },
    ]
    .flex_grow(1.0);

    container(
        row![16.0;
            info,
            control,
        ]
        .align_items(CrossAlign::Center)
        .fill_width(),
    )
    .pad_xy(0.0, 6.0)
    .fill_width()
}

/// Grouped settings card with a section title, hairline divider, and a stacked `rows`
/// slot (typically a `col![10.0; settings_row(...), ...]`).
#[must_use]
pub fn settings_section(theme: &ThemeTokens, title: &str, rows: impl View) -> impl View {
    container(
        col![12.0;
            text(title).font_size(14.0).bold(),
            divider(),
            container(rows).fill_width(),
        ]
        .fill_width(),
    )
    .pad_xy(16.0, 14.0)
    .rounded(theme.radius_md())
    .background(with_alpha(theme.surface, 0.78))
    .border(1.0, theme.border())
    .fill_width()
}

/// One-liner horizontal KPI strip built on [`kit::stat_card`].
///
/// Each tuple is `(label, value, hint, dot_color)`.
#[must_use]
pub fn metric_strip(theme: &ThemeTokens, items: &[(&str, &str, &str, Color)]) -> impl View {
    let mut strip = hstack(12.0);
    for &(label, value, hint, dot_color) in items {
        strip = strip.push(kit::stat_card(theme, label, value.to_owned(), hint, dot_color));
    }
    strip.fill_width()
}

/// Centered empty-state card featuring an accented icon medallion, headline, muted
/// caption, and primary call-to-action slot.
#[must_use]
pub fn empty_state_panel(
    theme: &ThemeTokens,
    icon_name: &str,
    title: &str,
    description: &str,
    action: impl View,
) -> impl View {
    let icon_badge = container(icon(icon_name, 24.0).color(theme.accent))
        .pad(12.0)
        .rounded(theme.radius_pill())
        .background(with_alpha(theme.accent, 0.14))
        .border(1.0, with_alpha(theme.accent, 0.35));

    container(
        col![10.0;
            icon_badge,
            text(title)
                .font_size(16.0)
                .bold()
                .text_align(TextAlignMode::Center),
            if !description.is_empty() {
                text(description)
                    .font_size(12.0)
                    .muted()
                    .text_align(TextAlignMode::Center)
            },
            container(action).pad_edges(6.0, 0.0, 0.0, 0.0),
        ]
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .fill_width(),
    )
    .pad_xy(28.0, 32.0)
    .rounded(theme.radius_lg())
    .background(with_alpha(theme.surface, 0.68))
    .border(1.0, theme.border())
    .fill_width()
}

/// Editorial / Linear-inspired feature card with a vertical left accent bar and
/// zero-padded step numeral (`01`, `02`, ...).
#[must_use]
pub fn feature_card(
    theme: &ThemeTokens,
    step_num: usize,
    title: &str,
    description: &str,
) -> impl View {
    let accent_bar = container(spacer())
        .width(3.0)
        .height(44.0)
        .rounded(theme.radius_pill())
        .background(theme.accent);

    let copy = col![4.0;
        txt!("{step_num:02}")
            .font_size(11.0)
            .bold()
            .mono()
            .color(theme.accent)
            .letter_spacing(1.2),
        text(title).font_size(15.0).bold(),
        if !description.is_empty() {
            text(description).font_size(12.0).muted().line_height(18.0)
        },
    ]
    .flex_grow(1.0);

    container(
        row![14.0;
            accent_bar,
            copy,
        ]
        .align_items(CrossAlign::Start)
        .fill_width(),
    )
    .pad_xy(16.0, 14.0)
    .rounded(theme.radius_md())
    .background(with_alpha(theme.surface, 0.78))
    .border(1.0, theme.border())
    .flex_grow(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_widgets::ViewNode;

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

    fn count_kind(node: &ViewNode, kind: &str) -> usize {
        usize::from(node.kind == kind)
            + node
                .children
                .iter()
                .map(|c| count_kind(c, kind))
                .sum::<usize>()
    }

    #[test]
    fn dashboard_shell_builds_sidebar_dividers_workspace_and_status_bar() {
        let theme = ThemeTokens::dark();
        let node = build_node(dashboard_shell(
            &theme,
            240.0,
            text("Nav"),
            text("Workspace"),
            text("Ready"),
        ));

        assert!(contains_kind(&node, "VDivider"));
        assert!(contains_kind(&node, "Divider"));
        assert!(contains_label(&node, "Nav"));
        assert!(contains_label(&node, "Workspace"));
        assert!(contains_label(&node, "Ready"));
    }

    #[test]
    fn split_hero_builds_editorial_columns_and_visual_pane() {
        let theme = ThemeTokens::dark();
        let node = build_node(split_hero(
            &theme,
            "v2.0",
            "Build Fast UIs",
            "Retained-mode Rust rendering at 120 FPS.",
            button("Get Started").style(ButtonStyle::Primary),
            text("3D Viewport"),
        ));

        assert!(contains_label(&node, "v2.0"));
        assert!(contains_label(&node, "Build Fast UIs"));
        assert!(contains_label(&node, "Get Started"));
        assert!(contains_label(&node, "3D Viewport"));
    }

    #[test]
    fn section_header_and_settings_section_compose_cleanly() {
        let theme = ThemeTokens::light();
        let header = build_node(section_header(
            "Preferences",
            "Tune display and rendering defaults",
            button("Reset"),
        ));
        assert!(contains_label(&header, "Preferences"));
        assert!(contains_label(&header, "Reset"));
        assert!(contains_kind(&header, "Spacer"));

        let section = build_node(settings_section(
            &theme,
            "Appearance",
            col![8.0;
                settings_row("Frosted Glass", "Enable backdrop blur", switch("Blur", true)),
                settings_row("Scale", "Interface zoom factor", slider(1.0, 0.5, 2.0)),
            ],
        ));
        assert!(contains_label(&section, "Appearance"));
        assert!(contains_label(&section, "Frosted Glass"));
        assert!(contains_kind(&section, "Divider"));
        assert!(contains_kind(&section, "Switch"));
        assert!(contains_kind(&section, "Slider"));
    }

    #[test]
    fn metric_strip_renders_one_stat_card_per_item() {
        let theme = ThemeTokens::dark();
        let items = [
            ("FPS", "120", "8.3 ms", theme.success()),
            ("Draw Calls", "42", "Batched", theme.accent),
            ("Memory", "18 MB", "GPU heap", theme.warning()),
        ];
        let node = build_node(metric_strip(&theme, &items));

        assert_eq!(count_kind(&node, "Dot"), 3);
        assert!(contains_label(&node, "FPS"));
        assert!(contains_label(&node, "120"));
        assert!(contains_label(&node, "Draw Calls"));
        assert!(contains_label(&node, "18 MB"));
    }

    #[test]
    fn empty_state_panel_includes_icon_copy_and_cta() {
        let theme = ThemeTokens::dark();
        let node = build_node(empty_state_panel(
            &theme,
            "folder",
            "No Projects Yet",
            "Create a workspace to get started.",
            button("New Project").style(ButtonStyle::Primary),
        ));

        assert!(contains_kind(&node, "Icon"));
        assert!(contains_label(&node, "folder"));
        assert!(contains_label(&node, "No Projects Yet"));
        assert!(contains_label(&node, "New Project"));
    }

    #[test]
    fn feature_card_formats_step_numeral_and_mounts_in_app() {
        let theme = ThemeTokens::dark();
        let node = build_node(feature_card(
            &theme,
            3,
            "Zero-Copy Layout",
            "Incremental dirty-flag propagation skips untouched subtrees.",
        ));

        assert!(contains_label(&node, "03"));
        assert!(contains_label(&node, "Zero-Copy Layout"));

        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        let frame = app.mount_and_render(
            col![16.0;
                section_header("Overview", "System summary", badge("Live")),
                metric_strip(&theme, &[("Nodes", "256", "Retained", theme.accent)]),
                feature_card(&theme, 1, "Composable", "Drop-in layout patterns."),
            ],
            Constraints {
                max_width: 960.0,
                max_height: 640.0,
            },
        );
        assert!(frame.layouts_recomputed > 0);
    }
}
