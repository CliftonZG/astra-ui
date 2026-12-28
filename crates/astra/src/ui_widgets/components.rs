#![forbid(unsafe_code)]
//! Opt-in pro navigation, badge, tab, and scrollable panel UI primitives built on [`ThemeTokens`].

use crate::prelude::*;
use astra_style_layout::{Color, ThemeTokens};

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a)
}

/// Top navigation bar with brand, centered links, trailing actions, and a hairline bottom divider.
pub fn navbar(
    theme: &ThemeTokens,
    brand: impl View + 'static,
    links: impl View + 'static,
    actions: impl View + 'static,
) -> impl View {
    col![0.0;
        container(
            row![16.0;
                brand,
                spacer(),
                links,
                spacer(),
                actions,
            ]
            .align_items(CrossAlign::Center)
            .fill_width(),
        )
        .pad_xy(16.0, 10.0)
        .background(with_alpha(theme.surface, 0.88))
        .fill_width(),
        divider(),
    ]
    .fill_width()
}

/// Compact rounded status or tag pill tinted with `color`.
pub fn pill_badge(theme: &ThemeTokens, label: &str, color: Color) -> impl View {
    container(
        txt!("{}", label)
            .font_size(11.0)
            .semibold()
            .color(color),
    )
    .pad_xy(10.0, 3.0)
    .rounded(theme.radius_pill())
    .background(with_alpha(color, 0.16))
    .border(1.0, with_alpha(color, 0.38))
}

/// Segmented pill tab bar with an active accent highlight and per-tab selection callback.
pub fn pill_tabs(
    theme: &ThemeTokens,
    labels: &[&str],
    active_idx: usize,
    on_select: impl Fn(usize) + Clone + 'static,
) -> impl View {
    let clear = Color::rgba(0.0, 0.0, 0.0, 0.0);
    let active_bg = with_alpha(theme.accent, 0.22);
    let active_border = with_alpha(theme.accent, 0.55);
    let hover_bg = with_alpha(theme.foreground, 0.06);

    let mut strip = hstack(4.0);
    for (idx, &label) in labels.iter().enumerate() {
        let is_active = idx == active_idx;
        let cb = on_select.clone();
        let text_color = if is_active {
            theme.foreground
        } else {
            theme.muted_foreground()
        };
        let bg = if is_active { active_bg } else { clear };
        let border = if is_active { active_border } else { clear };

        strip = strip.push(
            container(
                txt!("{}", label)
                    .font_size(12.5)
                    .semibold()
                    .color(text_color),
            )
            .pad_xy(12.0, 6.0)
            .rounded(theme.radius_pill())
            .background(bg)
            .hover_background(if is_active { active_bg } else { hover_bg })
            .border(1.0, border)
            .selected(is_active)
            .on_click(move || cb(idx)),
        );
    }

    container(strip.align_items(CrossAlign::Center))
        .pad(4.0)
        .rounded(theme.radius_pill())
        .background(with_alpha(theme.surface, 0.85))
        .border(1.0, theme.border())
}

/// Editorial underline tab bar with an active bottom accent indicator and hairline track.
pub fn underline_tabs(
    theme: &ThemeTokens,
    labels: &[&str],
    active_idx: usize,
    on_select: impl Fn(usize) + Clone + 'static,
) -> impl View {
    let clear = Color::rgba(0.0, 0.0, 0.0, 0.0);
    let mut strip = hstack(4.0);

    for (idx, &label) in labels.iter().enumerate() {
        let is_active = idx == active_idx;
        let cb = on_select.clone();
        let text_color = if is_active {
            theme.foreground
        } else {
            theme.muted_foreground()
        };
        let indicator_color = if is_active { theme.accent } else { clear };

        strip = strip.push(
            container(
                col![6.0;
                    txt!("{}", label)
                        .font_size(13.0)
                        .semibold()
                        .color(text_color),
                    container(spacer())
                        .height(2.0)
                        .rounded(theme.radius_pill())
                        .background(indicator_color)
                        .fill_width(),
                ],
            )
            .pad_edges(8.0, 12.0, 0.0, 12.0)
            .selected(is_active)
            .on_click(move || cb(idx)),
        );
    }

    col![0.0;
        strip.align_items(CrossAlign::End).fill_width(),
        divider(),
    ]
    .fill_width()
}

/// Ergonomic vertical [`scroll_view`] container with themed surface, border, and retained scroll ID.
pub fn scrollable_panel(scroll_id: &str, height: f32, child: impl View) -> impl View {
    let h = height.max(24.0);
    scroll_view(0.0, h, h)
        .scroll_id(scroll_id)
        .push(container(child).pad(12.0).fill_width())
        .rounded(10.0)
        .fill_width()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AstraApp, Constraints, StyleSheet, ThemeTokens};
    use astra_render::DrawCommand;
    use std::cell::Cell;
    use std::rc::Rc;

    fn viewport() -> Constraints {
        Constraints {
            max_width: 800.0,
            max_height: 400.0,
        }
    }

    #[test]
    fn navbar_renders_brand_links_actions_and_divider() {
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(
            navbar(
                &theme,
                txt!("Astra").bold(),
                row![12.0; txt!("Docs"), txt!("API")],
                button("Sign In"),
            ),
            viewport(),
        );
        let dl = app.display_list();
        let has_divider = dl
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::Hairline { .. }));
        assert!(has_divider, "navbar should render bottom hairline divider");
        assert!(dl.commands.len() >= 5);
    }

    #[test]
    fn pill_badge_renders_rounded_pill_and_label() {
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(pill_badge(&theme, "Healthy", theme.success()), viewport());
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
    fn pill_tabs_and_underline_tabs_fire_on_select_callbacks() {
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        let pill_picked = Rc::new(Cell::new(None::<usize>));
        let underline_picked = Rc::new(Cell::new(None::<usize>));
        let p_clone = Rc::clone(&pill_picked);
        let u_clone = Rc::clone(&underline_picked);

        app.mount_and_render(
            col![16.0;
                pill_tabs(&theme, &["Overview", "Metrics", "Logs"], 0, move |i| {
                    p_clone.set(Some(i));
                }),
                underline_tabs(&theme, &["Code", "Issues"], 1, move |i| {
                    u_clone.set(Some(i));
                }),
            ],
            viewport(),
        );

        let dl = app.display_list();
        assert!(
            dl.commands
                .iter()
                .any(|c| matches!(c, DrawCommand::Hairline { .. })),
            "underline_tabs should include a bottom hairline divider"
        );
        assert!(app.hit_targets.targets().len() >= 5);

        let targets = app.hit_targets.targets().to_vec();
        for target in &targets {
            let cx = target.rect.x + target.rect.width * 0.5;
            let cy = target.rect.y + target.rect.height * 0.5;
            if let Some(id) = app.pointer_click(cx, cy) {
                invoke_click_handler(&id);
            }
        }
        assert!(pill_picked.get().is_some(), "pill_tabs callback should fire");
        assert!(
            underline_picked.get().is_some(),
            "underline_tabs callback should fire"
        );
    }

    #[test]
    fn scrollable_panel_mounts_scroll_view_with_themed_chrome() {
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme, StyleSheet::default());
        app.mount_and_render(
            scrollable_panel(
                "activity_feed",
                140.0,
                col![8.0;
                    for i in 0..12 { txt!("Event row {}", i) }
                ],
            ),
            viewport(),
        );
        assert!(app.has_scroll_views);
        let dl = app.display_list();
        let pushes = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::PushClip { .. }))
            .count();
        let pops = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::PopClip))
            .count();
        assert_eq!(pushes, pops);
        assert!(pushes >= 1);
        assert!(dl
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::RoundedBorder { .. })));
    }
}
