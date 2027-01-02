//! Composable macOS Sequoia app widgets built on Astra's declarative `View` tree & Liquid Glass.

use crate::ui::{box_view, divider, spacer};
use astra_style_layout::{Color, ThemeMode, ThemeTokens};
use astra_widgets::{CrossAlign, HStack, HoverStyle, SemanticsRoleTag, Text, VStack, View, ViewExt};

const fn is_dark(theme: &ThemeTokens) -> bool {
    matches!(theme.mode, ThemeMode::Dark)
}

/// Authentic macOS unified window titlebar with traffic lights (`#FF5F57`, `#FEBC2E`, `#28C840`) & title/subtitle.
pub fn macos_window_header(theme: &ThemeTokens, title: &str, subtitle: &str) -> impl View {
    let dark = is_dark(theme);
    let bg = if dark {
        Color::rgba(0.15, 0.16, 0.19, 0.88)
    } else {
        Color::rgba(0.95, 0.96, 0.98, 0.92)
    };
    let fg = if dark { Color::rgba(0.95, 0.96, 0.99, 1.0) } else { Color::rgba(0.10, 0.11, 0.14, 1.0) };
    let muted = if dark { Color::rgba(0.60, 0.63, 0.70, 1.0) } else { Color::rgba(0.44, 0.46, 0.52, 1.0) };

    let lights = HStack::new(7.0)
        .push(box_view().width(11.0).height(11.0).rounded(5.5).background(Color::rgba(1.0, 0.37, 0.34, 1.0)))
        .push(box_view().width(11.0).height(11.0).rounded(5.5).background(Color::rgba(0.99, 0.74, 0.18, 1.0)))
        .push(box_view().width(11.0).height(11.0).rounded(5.5).background(Color::rgba(0.16, 0.79, 0.25, 1.0)))
        .align_items(CrossAlign::Center);

    let title_stack = VStack::new(1.0)
        .push(Text::new(title).font_size(12.5).bold().foreground(fg))
        .push(Text::new(subtitle).font_size(10.0).foreground(muted))
        .align_items(CrossAlign::Center);

    HStack::new(12.0)
        .push(lights)
        .push(spacer())
        .push(title_stack)
        .push(spacer())
        .push(box_view().width(47.0).height(1.0))
        .align_items(CrossAlign::Center)
        .pad_xy(14.0, 10.0)
        .rounded(12.0)
        .background(bg)
        .frosted_glass(18.0)
        .border(1.0, if dark { [1.0, 1.0, 1.0, 0.10] } else { [0.0, 0.0, 0.0, 0.08] })
}

/// Authentic macOS Source List sidebar item with translucent selection pill and optional count badge.
pub fn macos_sidebar_item(
    theme: &ThemeTokens,
    label: &str,
    badge: Option<&str>,
    selected: bool,
    on_click: impl FnMut() + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let sel_bg = if dark {
        Color::rgba(0.08, 0.46, 0.96, 0.85)
    } else {
        Color::rgba(0.04, 0.48, 0.98, 0.92)
    };
    let fg = if selected {
        Color::rgba(1.0, 1.0, 1.0, 1.0)
    } else if dark {
        Color::rgba(0.88, 0.90, 0.95, 0.95)
    } else {
        Color::rgba(0.16, 0.18, 0.22, 0.95)
    };
    let badge_fg = if selected {
        Color::rgba(0.92, 0.96, 1.0, 0.92)
    } else if dark {
        Color::rgba(0.58, 0.62, 0.70, 0.95)
    } else {
        Color::rgba(0.45, 0.48, 0.54, 0.95)
    };

    let mut row = HStack::new(8.0)
        .push(Text::new(label).font_size(12.0).foreground(fg))
        .push(spacer());
    if let Some(b) = badge {
        row = row.push(Text::new(b).font_size(10.5).foreground(badge_fg));
    }

    let hover_bg: [f32; 4] = if selected {
        sel_bg.into()
    } else if dark {
        [1.0, 1.0, 1.0, 0.07]
    } else {
        [0.0, 0.0, 0.0, 0.05]
    };
    row.align_items(CrossAlign::Center)
        .pad_xy(10.0, 6.0)
        .rounded(7.0)
        .background(if selected { sel_bg } else { Color::rgba(0.0, 0.0, 0.0, 0.0) })
        .hover_style(HoverStyle {
            background: Some(hover_bg),
            transition_secs: Some(0.14),
            ..HoverStyle::default()
        })
        .role(SemanticsRoleTag::Tab)
        .a11y_label(label)
        .on_click(on_click)
}

/// Authentic macOS Inspector collapsible `DisclosureGroup` with `▾`/`▸` chevron header.
pub fn macos_disclosure_group<V: View + 'static>(
    theme: &ThemeTokens,
    title: &str,
    expanded: bool,
    on_toggle: impl FnMut() + 'static,
    content: V,
) -> impl View {
    let dark = is_dark(theme);
    let fg = if dark { Color::rgba(0.92, 0.94, 0.98, 1.0) } else { Color::rgba(0.10, 0.11, 0.14, 1.0) };
    let chev_col = if dark { Color::rgba(0.62, 0.66, 0.74, 1.0) } else { Color::rgba(0.42, 0.45, 0.52, 1.0) };
    let bg = if dark {
        Color::rgba(0.13, 0.14, 0.17, 0.80)
    } else {
        Color::rgba(0.98, 0.98, 1.0, 0.88)
    };

    let header = HStack::new(6.0)
        .push(Text::new(if expanded { "▾" } else { "▸" }).font_size(11.0).foreground(chev_col))
        .push(Text::new(title).font_size(12.0).bold().foreground(fg))
        .push(spacer())
        .align_items(CrossAlign::Center)
        .pad_xy(12.0, 8.0)
        .rounded(8.0)
        .hover_style(HoverStyle {
            background: Some(if dark { [1.0, 1.0, 1.0, 0.05] } else { [0.0, 0.0, 0.0, 0.04] }),
            transition_secs: Some(0.14),
            ..HoverStyle::default()
        })
        .role(SemanticsRoleTag::Button)
        .a11y_label(title)
        .on_click(on_toggle);

    let mut card = VStack::new(0.0).push(header);
    if expanded {
        card = card
            .push(divider())
            .push(VStack::new(6.0).push(content).padding(12.0));
    }

    card.rounded(11.0)
        .background(bg)
        .frosted_glass(14.0)
        .border(1.0, if dark { [1.0, 1.0, 1.0, 0.09] } else { [0.0, 0.0, 0.0, 0.07] })
}

/// Authentic macOS Liquid Glass floating popover card (`frosted_glass(24.0)` + specular rim + shadow).
pub fn macos_popover_card<V: View + 'static>(
    theme: &ThemeTokens,
    title: &str,
    body: V,
) -> impl View {
    let dark = is_dark(theme);
    let bg = if dark {
        Color::rgba(0.14, 0.15, 0.20, 0.72)
    } else {
        Color::rgba(0.99, 0.99, 1.0, 0.80)
    };
    let fg = if dark { Color::rgba(0.96, 0.97, 1.0, 1.0) } else { Color::rgba(0.09, 0.10, 0.13, 1.0) };

    VStack::new(8.0)
        .push(Text::new(title).font_size(12.5).bold().foreground(fg))
        .push(body)
        .padding(14.0)
        .rounded(14.0)
        .background(bg)
        .frosted_glass(24.0)
        .border(1.0, if dark { [1.0, 1.0, 1.0, 0.16] } else { [1.0, 1.0, 1.0, 0.78] })
        .shadow(24.0, [0.0, 0.0, 0.0, if dark { 0.44 } else { 0.15 }])
}
