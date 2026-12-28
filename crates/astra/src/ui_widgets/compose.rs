//! Opt-in Jetpack Compose & Material 3-inspired UI primitives (`BadgedBox`, `AlertDialog`,
//! `Snackbar`, `AnimatedVisibility`, `Masthead`, `AnnouncementBar`, `FAB`, `ListItem`,
//! `NavigationBar`, `AssistChip`, and `ModalBottomSheet` shell).

use crate::prelude::*;
use astra_style_layout::{Color, ThemeTokens};

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a)
}

/// Jetpack Compose `BadgedBox` + `Badge`: anchors a notification count or dot badge at the
/// top-right corner of any anchor view (icon, avatar, nav item).
#[must_use]
pub fn badged_box(
    theme: &ThemeTokens,
    badge_text: Option<&str>,
    badge_color: Color,
    anchor: impl View + 'static,
) -> impl View {
    let badge_view = if let Some(label) = badge_text {
        container(txt!("{}", label).font_size(10.0).bold().color(Color::WHITE))
            .pad_xy(6.0, 2.0)
            .rounded(theme.radius_pill())
            .background(badge_color)
    } else {
        container(dot(8.0).background(badge_color))
            .pad(1.0)
            .rounded(theme.radius_pill())
            .background(theme.background)
    };

    zstack()
        .push(container(anchor).pad_edges(6.0, 10.0, 0.0, 0.0))
        .push(
            row![0.0;
                spacer(),
                badge_view,
            ]
            .fill_width(),
        )
}

/// Material 3 / Jetpack Compose `AlertDialog` with translucent scrim, icon, title, body,
/// and confirm/dismiss action slots.
#[must_use]
pub fn alert_dialog(
    theme: &ThemeTokens,
    icon_name: Option<&str>,
    title: &str,
    body: &str,
    dismiss_btn: impl View + 'static,
    confirm_btn: impl View + 'static,
) -> impl View {
    let mut header = vstack(8.0);
    if let Some(name) = icon_name {
        header = header.push(icon(name, 22.0));
    }
    header = header
        .push(txt!("{}", title).font_size(18.0).bold())
        .push(txt!("{}", body).font_size(13.0).muted().wrap(true));

    let dialog = container(
        col![18.0;
            header,
            row![10.0;
                spacer(),
                dismiss_btn,
                confirm_btn,
            ]
            .align_items(CrossAlign::Center)
            .fill_width(),
        ]
        .fill_width(),
    )
    .width(420.0)
    .pad(22.0)
    .rounded(theme.radius_lg())
    .background(theme.surface)
    .border(1.0, theme.border())
    .shadow(24.0, Color::rgba(0.0, 0.0, 0.0, 0.45));

    container(
        col![0.0;
            spacer(),
            row![0.0; spacer(), dialog, spacer()].fill_width(),
            spacer(),
        ]
        .fill_max_size(),
    )
    .background(Color::rgba(0.0, 0.0, 0.0, 0.55))
    .fill_max_size()
}

/// Jetpack Compose `Snackbar`: compact high-contrast status bar with optional inline action.
#[must_use]
pub fn snackbar(
    theme: &ThemeTokens,
    message: &str,
    action_label: Option<&str>,
    on_action: impl Fn() + 'static,
) -> impl View {
    let mut content = hstack(14.0).push(txt!("{}", message).font_size(13.0).flex_grow(1.0));

    if let Some(label) = action_label {
        content = content.push(
            button(label)
                .style(ButtonStyle::Ghost)
                .on_click(on_action),
        );
    }

    container(content.align_items(CrossAlign::Center).fill_width())
        .pad_xy(16.0, 11.0)
        .rounded(theme.radius_md())
        .background(with_alpha(theme.surface, 0.96))
        .border(1.0, with_alpha(theme.accent, 0.35))
        .shadow(14.0, Color::rgba(0.0, 0.0, 0.0, 0.35))
        .fill_width()
}

/// Jetpack Compose `AnimatedVisibility`: eases opacity in/out using `CubicBezier::EASE_IN_OUT`
/// and collapses to zero-size when hidden and settled.
#[must_use]
pub fn animated_visibility(
    visible: bool,
    elapsed_secs: f32,
    duration_secs: f32,
    child: impl View + 'static,
) -> impl View {
    let dur = duration_secs.max(0.001);
    let t = (elapsed_secs / dur).clamp(0.0, 1.0);
    let eased = CubicBezier::EASE_IN_OUT.sample(t);
    let alpha = if visible { eased } else { 1.0 - eased };

    either_view(
        alpha > 0.001,
        move || container(child).opacity(alpha).fill_width(),
        || container(spacer()).width(0.0).height(0.0),
    )
}

/// Full-width editorial `Masthead` banner with eyebrow pill, display title, subtitle, and actions.
#[must_use]
pub fn masthead(
    theme: &ThemeTokens,
    eyebrow: &str,
    title: &str,
    subtitle: &str,
    actions: impl View + 'static,
) -> impl View {
    let a = theme.accent;
    container(
        zstack()
            .push(linear_gradient_fill(
                135.0,
                [a.r, a.g, a.b, 0.16],
                [0.0, 0.0, 0.0, 0.0],
            ))
            .push(
                col![12.0;
                    container(txt!("{}", eyebrow).font_size(11.0).bold().color(theme.accent))
                        .pad_xy(10.0, 4.0)
                        .rounded(theme.radius_pill())
                        .background(with_alpha(theme.accent, 0.14))
                        .border(1.0, with_alpha(theme.accent, 0.35)),
                    txt!("{}", title).font_size(30.0).bold(),
                    txt!("{}", subtitle).font_size(14.0).muted().wrap(true),
                    actions,
                ]
                .pad_xy(28.0, 26.0)
                .fill_width(),
            ),
    )
    .background(theme.surface)
    .border(1.0, theme.border())
    .fill_width()
}

/// Top site-wide `AnnouncementBar` with accent badge, message, CTA button, and dismiss control.
#[must_use]
pub fn announcement_bar(
    theme: &ThemeTokens,
    badge_text: &str,
    message: &str,
    action_label: Option<&str>,
    on_action: impl Fn() + 'static,
    on_dismiss: impl Fn() + 'static,
) -> impl View {
    let mut inner = hstack(10.0)
        .push(
            container(txt!("{}", badge_text).font_size(10.0).bold().color(Color::WHITE))
                .pad_xy(8.0, 3.0)
                .rounded(theme.radius_pill())
                .background(theme.accent),
        )
        .push(txt!("{}", message).font_size(12.0).flex_grow(1.0));

    if let Some(label) = action_label {
        inner = inner.push(button(label).style(ButtonStyle::Ghost).on_click(on_action));
    }

    inner = inner.push(
        container(icon("close", 14.0))
            .pad(6.0)
            .rounded(theme.radius_sm())
            .on_click(on_dismiss),
    );

    container(inner.align_items(CrossAlign::Center).fill_width())
        .pad_xy(14.0, 8.0)
        .background(with_alpha(theme.accent, 0.14))
        .border(1.0, with_alpha(theme.accent, 0.32))
        .fill_width()
}

/// Jetpack Compose `FloatingActionButton` / `ExtendedFloatingActionButton`.
#[must_use]
pub fn floating_action_button(
    theme: &ThemeTokens,
    icon_name: &str,
    label: Option<&str>,
    on_click: impl Fn() + 'static,
) -> impl View {
    let mut inner = hstack(8.0).push(icon(icon_name, 18.0));

    if let Some(text_label) = label {
        inner = inner.push(txt!("{}", text_label).font_size(13.0).bold().color(Color::WHITE));
    }

    container(inner.align_items(CrossAlign::Center))
        .pad_xy(if label.is_some() { 18.0 } else { 14.0 }, 14.0)
        .rounded(if label.is_some() { theme.radius_lg() } else { theme.radius_pill() })
        .background(theme.accent)
        .shadow(16.0, Color::rgba(0.0, 0.0, 0.0, 0.40))
        .on_click(on_click)
}

/// Material 3 / Jetpack Compose `ListItem` 3-slot row (leading icon, headline + supporting text, trailing).
#[must_use]
pub fn list_item(
    theme: &ThemeTokens,
    leading_icon: Option<&str>,
    headline: &str,
    supporting_text: &str,
    trailing: impl View + 'static,
) -> impl View {
    let mut row_view = hstack(12.0);
    if let Some(name) = leading_icon {
        row_view = row_view.push(
            container(icon(name, 16.0))
                .pad(8.0)
                .rounded(theme.radius_sm())
                .background(with_alpha(theme.accent, 0.12)),
        );
    }

    let mut text_col = vstack(2.0).push(txt!("{}", headline).font_size(13.5).semibold());
    if !supporting_text.is_empty() {
        text_col = text_col.push(txt!("{}", supporting_text).font_size(11.5).muted());
    }

    row_view = row_view.push(text_col.flex_grow(1.0)).push(trailing);

    container(row_view.align_items(CrossAlign::Center).fill_width())
        .pad_xy(14.0, 10.0)
        .rounded(theme.radius_sm())
        .background(with_alpha(theme.surface, 0.72))
        .border(1.0, theme.border())
        .fill_width()
}

/// Jetpack Compose Material 3 `NavigationBar` (bottom icon + label tabs with active pill indicator).
#[must_use]
pub fn bottom_nav_bar(
    theme: &ThemeTokens,
    items: &[(&str, &str)],
    active_idx: usize,
    on_select: impl Fn(usize) + Clone + 'static,
) -> impl View {
    let clear = Color::rgba(0.0, 0.0, 0.0, 0.0);
    let mut bar = hstack(8.0);

    for (idx, &(icon_name, label)) in items.iter().enumerate() {
        let active = idx == active_idx;
        let cb = on_select.clone();
        let pill_bg = if active { with_alpha(theme.accent, 0.22) } else { clear };
        let fg = if active { theme.foreground } else { theme.muted_foreground() };

        bar = bar.push(
            container(
                col![4.0;
                    container(icon(icon_name, 16.0))
                        .pad_xy(16.0, 4.0)
                        .rounded(theme.radius_pill())
                        .background(pill_bg),
                    txt!("{}", label).font_size(11.0).semibold().color(fg),
                ]
                .align_items(CrossAlign::Center),
            )
            .pad_xy(8.0, 6.0)
            .flex_grow(1.0)
            .on_click(move || cb(idx)),
        );
    }

    container(bar.align_items(CrossAlign::Center).fill_width())
        .pad_xy(12.0, 8.0)
        .background(theme.surface)
        .border(1.0, theme.border())
        .fill_width()
}

/// Material 3 / Jetpack Compose `AssistChip` with leading icon and border.
#[must_use]
pub fn assist_chip(
    theme: &ThemeTokens,
    icon_name: &str,
    label: &str,
    on_click: impl Fn() + 'static,
) -> impl View {
    container(
        row![6.0;
            icon(icon_name, 14.0),
            txt!("{}", label).font_size(12.0).semibold(),
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(11.0, 6.0)
    .rounded(theme.radius_sm())
    .background(with_alpha(theme.surface, 0.85))
    .border(1.0, theme.border())
    .on_click(on_click)
}

/// Material 3 / Jetpack Compose `ModalBottomSheet` shell with drag handle pill and header.
#[must_use]
pub fn bottom_sheet_shell(
    theme: &ThemeTokens,
    title: &str,
    content: impl View + 'static,
) -> impl View {
    let handle = container(spacer())
        .width(36.0)
        .height(4.0)
        .rounded(theme.radius_pill())
        .background(with_alpha(theme.foreground, 0.25));

    container(
        col![12.0;
            row![0.0; spacer(), handle, spacer()].fill_width(),
            txt!("{}", title).font_size(16.0).bold(),
            divider(),
            content,
        ]
        .fill_width(),
    )
    .pad(20.0)
    .rounded(theme.radius_lg())
    .background(theme.surface)
    .border(1.0, theme.border())
    .shadow(22.0, Color::rgba(0.0, 0.0, 0.0, 0.45))
    .fill_width()
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_style_layout::Constraints;
    use std::cell::Cell;
    use std::rc::Rc;

    fn viewport() -> Constraints {
        Constraints {
            max_width: 960.0,
            max_height: 640.0,
        }
    }

    #[test]
    fn badged_box_and_announcement_bar_render() {
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(
            col![12.0;
                announcement_bar(&theme, "NEW", "Astra UI v0.4 shipped", Some("Read"), || {}, || {}),
                badged_box(&theme, Some("9+"), theme.danger(), icon("bell", 18.0)),
                badged_box(&theme, None, theme.success(), icon("bell", 18.0)),
            ],
            viewport(),
        );
        assert!(!app.display_list().commands.is_empty());
    }

    #[test]
    fn alert_dialog_snackbar_and_masthead_mount() {
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(
            col![12.0;
                masthead(&theme, "RELEASE", "Astra UI", "Native Rust speed with web polish.", button("Start")),
                snackbar(&theme, "Saved dxmt.conf", Some("Undo"), || {}),
                alert_dialog(&theme, Some("warning"), "Reset?", "This clears local cache.", button("Cancel"), button("Confirm")),
            ],
            viewport(),
        );
        assert!(!app.display_list().commands.is_empty());
    }

    #[test]
    fn animated_visibility_collapses_when_hidden_and_settled() {
        let hidden = animated_visibility(false, 1.0, 0.3, text("Secret"));
        let mut id = 1;
        let hidden_node = hidden.into_node(&mut id);
        assert_eq!(hidden_node.modifiers.width, Some(0.0));
        assert_eq!(hidden_node.modifiers.height, Some(0.0));

        let shown = animated_visibility(true, 1.0, 0.3, text("Visible"));
        let mut id2 = 1;
        let shown_node = shown.into_node(&mut id2);
        assert_eq!(shown_node.modifiers.opacity, Some(1.0));
    }

    #[test]
    fn compose_extras_fab_list_item_bottom_nav_and_sheet_render() {
        let theme = ThemeTokens::dark();
        let picked = Rc::new(Cell::new(None));
        let p = Rc::clone(&picked);
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(
            col![10.0;
                floating_action_button(&theme, "plus", Some("New"), || {}),
                assist_chip(&theme, "sparkles", "Auto-tune", || {}),
                list_item(&theme, Some("sliders"), "Async Pipelines", "Eliminates shader stalls", switch("", true)),
                bottom_sheet_shell(&theme, "Quick Actions", text("Sheet content")),
                bottom_nav_bar(&theme, &[("play", "Launch"), ("grid", "Sessions")], 0, move |i| p.set(Some(i))),
            ],
            viewport(),
        );
        assert!(!app.display_list().commands.is_empty());
    }
}
