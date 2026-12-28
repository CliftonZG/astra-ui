//! Opt-in shadcn-style composable dashboard component recipes built on [`ThemeTokens`].

use crate::prelude::*;
use astra_style_layout::{Color, ThemeTokens};

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a)
}

/// Glassmorphic bento surface card with hairline border and top highlight.
pub fn bento_card(theme: &ThemeTokens, child: impl View) -> impl View {
    container(
        col![0.0;
            container(spacer())
                .height(1.0)
                .background(Color::rgba(1.0, 1.0, 1.0, 0.08))
                .fill_width(),
            container(child).pad(16.0).fill_width(),
        ],
    )
    .rounded(theme.radius_md())
    .background(with_alpha(theme.surface, 0.68))
    .frosted_glass(14.0)
    .border(1.0, theme.border())
    .fill_width()
}

/// Hero banner card with ambient linear gradient, radial glow, and frosted glass.
pub fn hero_banner(theme: &ThemeTokens, child: impl View) -> impl View {
    let a = theme.accent;
    container(
        zstack()
            .push(
                linear_gradient_fill(135.0, [a.r, a.g, a.b, 0.22], [0.0, 0.0, 0.0, 0.0])
                    .rounded(theme.radius_lg()),
            )
            .push(
                radial_glow_fill([a.r, a.g, a.b, 0.16], [0.0, 0.0, 0.0, 0.0])
                    .rounded(theme.radius_lg()),
            )
            .push(
                col![0.0;
                    container(spacer())
                        .height(2.0)
                        .background(theme.accent)
                        .fill_width(),
                    container(child).pad(20.0).fill_width(),
                ],
            ),
    )
    .rounded(theme.radius_lg())
    .background(with_alpha(theme.surface, 0.72))
    .frosted_glass(18.0)
    .border(1.0, with_alpha(theme.accent, 0.45))
    .fill_width()
}

/// Left-aligned sidebar navigation item with icon and active accent bar.
pub fn sidebar_nav_item(
    theme: &ThemeTokens,
    icon_name: &str,
    label: &str,
    active: bool,
    on_click: impl Fn() + 'static,
) -> impl View {
    let clear = Color::rgba(0.0, 0.0, 0.0, 0.0);
    let bg = if active { with_alpha(theme.accent, 0.18) } else { clear };
    let border = if active { with_alpha(theme.accent, 0.45) } else { clear };
    let bar = if active { theme.accent } else { clear };
    container(
        row![10.0;
            container(spacer()).width(3.0).height(16.0).rounded(theme.radius_pill()).background(bar),
            icon(icon_name, 15.0),
            txt!("{}", label).font_size(13.0).bold(),
            spacer(),
        ]
        .align_items(CrossAlign::Center)
        .fill_width(),
    )
    .pad_xy(10.0, 9.0)
    .rounded(theme.radius_sm())
    .background(bg)
    .border(1.0, border)
    .fill_width()
    .on_click(on_click)
}

/// Compact KPI / telemetry stat tile with semantic status dot.
pub fn stat_card(
    theme: &ThemeTokens,
    label: &str,
    value: impl Into<String>,
    hint: &str,
    dot_color: Color,
) -> impl View {
    let value = value.into();
    container(
        col![4.0;
            row![6.0;
                dot(6.0).background(dot_color),
                txt!("{}", label).font_size(10.0).bold().muted(),
            ]
            .align_items(CrossAlign::Center),
            txt!("{}", value).font_size(18.0).bold(),
            txt!("{}", hint).font_size(11.0).muted(),
        ],
    )
    .pad_xy(12.0, 10.0)
    .rounded(theme.radius_md())
    .background(theme.surface)
    .border(1.0, theme.border())
    .flex_grow(1.0)
}

/// Pill-shaped semantic status badge with dot indicator.
pub fn status_badge(theme: &ThemeTokens, label: &str, color: Color) -> impl View {
    container(
        row![6.0;
            dot(6.0).background(color),
            txt!("{}", label).font_size(10.0).bold(),
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(10.0, 4.0)
    .rounded(theme.radius_pill())
    .background(with_alpha(color, 0.16))
    .border(1.0, with_alpha(color, 0.40))
}

/// Rich-media hero card layering a `Cover`-fitted texture beneath a gradient scrim and content slot.
pub fn media_hero_card(
    theme: &ThemeTokens,
    texture_id: u64,
    width: f32,
    height: f32,
    overlay: impl View,
) -> impl View {
    container(
        zstack()
            .push(
                image_view(texture_id, width, height)
                    .fit(crate::ui_widgets::rich_widgets::ImageFit::Cover),
            )
            .push(
                linear_gradient_fill(
                    180.0,
                    [0.04, 0.05, 0.08, 0.15],
                    [0.04, 0.05, 0.08, 0.88],
                )
                .rounded(theme.radius_lg()),
            )
            .push(container(overlay).pad(20.0).fill_width()),
    )
    .rounded(theme.radius_lg())
    .border(1.0, with_alpha(theme.accent, 0.40))
    .fill_width()
}

/// Centered floating pill navigation bar (Inspo / macOS utility-bar pattern).
pub fn floating_pill_nav(theme: &ThemeTokens, items: impl View + 'static) -> impl View {
    container(
        row![6.0;
            items,
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(8.0, 6.0)
    .rounded(theme.radius_pill())
    .background(with_alpha(theme.surface, 0.86))
    .border(1.0, theme.border())
}

/// Centered `⌘K` command-palette shell card with hairline border and search header slot.
pub fn command_palette_shell(
    theme: &ThemeTokens,
    search_header: impl View,
    results: impl View,
) -> impl View {
    container(
        col![10.0;
            container(search_header).pad_xy(14.0, 10.0).fill_width(),
            divider(),
            container(results).pad_xy(10.0, 8.0).fill_width(),
        ],
    )
    .width(560.0)
    .rounded(theme.radius_lg())
    .background(with_alpha(theme.surface, 0.94))
    .border(1.0, theme.border())
}
