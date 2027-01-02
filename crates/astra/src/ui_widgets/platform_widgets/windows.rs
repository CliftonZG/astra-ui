//! Composable Windows 11 (Fluent 2 / Mica) app widgets built on Astra's declarative `View` tree.

use crate::ui::{box_view, divider, spacer};
use astra_style_layout::{Color, ThemeMode, ThemeTokens};
use astra_widgets::{
    CrossAlign, HStack, HoverStyle, MainJustify, SemanticsRoleTag, Text, VStack, View, ViewExt,
};

const fn is_dark(theme: &ThemeTokens) -> bool {
    matches!(theme.mode, ThemeMode::Dark)
}

/// Severity level for a Windows 11 Fluent 2 [`fluent_info_bar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FluentInfoSeverity {
    Informational,
    Success,
    Warning,
    Error,
}

/// Authentic Windows 11 Fluent 2 Accent CTA button (`#60CDFF` dark / `#005FB8` light, crisp 5px radius).
pub fn fluent_accent_button(
    theme: &ThemeTokens,
    label: &str,
    on_click: impl FnMut() + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let bg = if dark {
        Color::rgba(0.38, 0.80, 1.0, 1.0)
    } else {
        Color::rgba(0.0, 0.37, 0.72, 1.0)
    };
    let fg = if dark {
        Color::rgba(0.03, 0.07, 0.12, 1.0)
    } else {
        Color::rgba(1.0, 1.0, 1.0, 1.0)
    };
    let hover = if dark {
        [0.48, 0.85, 1.0, 1.0]
    } else {
        [0.06, 0.44, 0.80, 1.0]
    };

    HStack::new(0.0)
        .push(Text::new(label).font_size(11.5).bold().foreground(fg))
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .pad_xy(14.0, 7.0)
        .rounded(5.0)
        .background(bg)
        .hover_style(HoverStyle {
            background: Some(hover),
            transition_secs: Some(0.14),
            ..HoverStyle::default()
        })
        .role(SemanticsRoleTag::Button)
        .a11y_label(label)
        .on_click(on_click)
}

/// Authentic Windows 11 Fluent 2 `ToggleSwitch` (`42×22` pill, `#60CDFF` accent when on, subtle outline when off).
pub fn fluent_toggle_switch(
    theme: &ThemeTokens,
    label: &str,
    on: bool,
    on_toggle: impl FnMut() + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let accent = if dark {
        Color::rgba(0.38, 0.80, 1.0, 1.0)
    } else {
        Color::rgba(0.0, 0.37, 0.72, 1.0)
    };
    let fg = if dark { Color::rgba(0.95, 0.96, 0.99, 1.0) } else { Color::rgba(0.10, 0.11, 0.14, 1.0) };
    let muted = if dark { Color::rgba(0.66, 0.69, 0.76, 1.0) } else { Color::rgba(0.40, 0.42, 0.48, 1.0) };

    let thumb_col = if on {
        if dark { Color::rgba(0.04, 0.08, 0.14, 1.0) } else { Color::rgba(1.0, 1.0, 1.0, 1.0) }
    } else if dark {
        Color::rgba(0.76, 0.79, 0.86, 1.0)
    } else {
        Color::rgba(0.38, 0.40, 0.46, 1.0)
    };

    let pill = HStack::new(0.0)
        .push(box_view().width(13.0).height(13.0).rounded(6.5).background(thumb_col))
        .align_items(CrossAlign::Center)
        .justify_content(if on { MainJustify::End } else { MainJustify::Start })
        .pad_xy(4.0, 3.0)
        .width(42.0)
        .height(21.0)
        .rounded(10.5)
        .background(if on { accent } else { Color::rgba(0.0, 0.0, 0.0, 0.0) })
        .border(if on { 0.0 } else { 1.2 }, if dark { [0.58, 0.61, 0.68, 0.85] } else { [0.44, 0.46, 0.52, 0.9] });

    HStack::new(10.0)
        .push(Text::new(label).font_size(12.0).foreground(fg))
        .push(spacer())
        .push(Text::new(if on { "On" } else { "Off" }).font_size(11.0).foreground(muted))
        .push(pill)
        .align_items(CrossAlign::Center)
        .pad_xy(10.0, 6.0)
        .rounded(6.0)
        .hover_style(HoverStyle {
            background: Some(if dark { [1.0, 1.0, 1.0, 0.045] } else { [0.0, 0.0, 0.0, 0.04] }),
            transition_secs: Some(0.14),
            ..HoverStyle::default()
        })
        .role(SemanticsRoleTag::Switch)
        .a11y_label(label)
        .on_click(on_toggle)
}

/// Authentic Windows 11 Fluent 2 `InfoBar` with glyph status badge, severity-tinted Mica surface, and compact button.
pub fn fluent_info_bar(
    theme: &ThemeTokens,
    severity: FluentInfoSeverity,
    title: &str,
    message: &str,
    action_label: &str,
    on_action: impl FnMut() + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let (badge_col, badge_glyph, tint_bg, tint_border) = match severity {
        FluentInfoSeverity::Informational => (
            Color::rgba(0.38, 0.78, 1.0, 1.0),
            "i",
            if dark { Color::rgba(0.11, 0.15, 0.21, 0.92) } else { Color::rgba(0.92, 0.96, 1.0, 0.98) },
            if dark { [0.38, 0.78, 1.0, 0.18] } else { [0.0, 0.40, 0.80, 0.18] },
        ),
        FluentInfoSeverity::Success => (
            Color::rgba(0.42, 0.82, 0.44, 1.0),
            "✓",
            if dark { Color::rgba(0.11, 0.18, 0.13, 0.92) } else { Color::rgba(0.91, 0.98, 0.92, 0.98) },
            if dark { [0.42, 0.82, 0.44, 0.20] } else { [0.16, 0.58, 0.24, 0.20] },
        ),
        FluentInfoSeverity::Warning => (
            Color::rgba(0.99, 0.78, 0.22, 1.0),
            "!",
            if dark { Color::rgba(0.20, 0.17, 0.10, 0.92) } else { Color::rgba(1.0, 0.97, 0.89, 0.98) },
            if dark { [0.99, 0.78, 0.22, 0.20] } else { [0.74, 0.52, 0.04, 0.20] },
        ),
        FluentInfoSeverity::Error => (
            Color::rgba(0.99, 0.42, 0.42, 1.0),
            "×",
            if dark { Color::rgba(0.22, 0.12, 0.13, 0.92) } else { Color::rgba(1.0, 0.92, 0.93, 0.98) },
            if dark { [0.99, 0.42, 0.42, 0.22] } else { [0.78, 0.16, 0.18, 0.20] },
        ),
    };
    let fg = if dark { Color::rgba(0.96, 0.97, 1.0, 1.0) } else { Color::rgba(0.10, 0.11, 0.14, 1.0) };
    let muted = if dark { Color::rgba(0.74, 0.78, 0.84, 0.95) } else { Color::rgba(0.32, 0.34, 0.40, 0.95) };

    let badge = HStack::new(0.0)
        .push(Text::new(badge_glyph).font_size(10.0).bold().foreground(Color::rgba(0.05, 0.08, 0.06, 1.0)))
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .width(18.0)
        .height(18.0)
        .rounded(9.0)
        .background(badge_col);

    let action = HStack::new(0.0)
        .push(Text::new(action_label).font_size(11.0).foreground(fg))
        .align_items(CrossAlign::Center)
        .pad_xy(10.0, 5.0)
        .rounded(5.0)
        .background(if dark { Color::rgba(1.0, 1.0, 1.0, 0.08) } else { Color::rgba(0.0, 0.0, 0.0, 0.06) })
        .border(1.0, if dark { [1.0, 1.0, 1.0, 0.06] } else { [0.0, 0.0, 0.0, 0.08] })
        .hover_style(HoverStyle {
            background: Some(if dark { [1.0, 1.0, 1.0, 0.14] } else { [0.0, 0.0, 0.0, 0.10] }),
            transition_secs: Some(0.14),
            ..HoverStyle::default()
        })
        .role(SemanticsRoleTag::Button)
        .a11y_label(action_label)
        .on_click(on_action);

    HStack::new(10.0)
        .push(badge)
        .push(
            VStack::new(2.0)
                .push(Text::new(title).font_size(12.0).bold().foreground(fg))
                .push(Text::new(message).font_size(10.5).foreground(muted)),
        )
        .push(spacer())
        .push(action)
        .align_items(CrossAlign::Center)
        .pad_xy(12.0, 10.0)
        .rounded(8.0)
        .background(tint_bg)
        .border(1.0, tint_border)
}

/// Authentic Windows 11 `NavigationView` item with subtle tinted selection fill, glyph slot, and 3px left accent pill.
pub fn fluent_nav_item(
    theme: &ThemeTokens,
    label: &str,
    selected: bool,
    on_click: impl FnMut() + 'static,
) -> impl View {
    fluent_nav_item_glyph(theme, "•", label, selected, on_click)
}

/// Windows 11 `NavigationView` item with a custom leading glyph (`"⚙"`, `"◈"`, `"⛨"`, etc.).
pub fn fluent_nav_item_glyph(
    theme: &ThemeTokens,
    glyph: &str,
    label: &str,
    selected: bool,
    on_click: impl FnMut() + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let accent = if dark {
        Color::rgba(0.38, 0.80, 1.0, 1.0)
    } else {
        Color::rgba(0.0, 0.37, 0.72, 1.0)
    };
    let sel_bg = if dark {
        Color::rgba(0.20, 0.22, 0.27, 0.92)
    } else {
        Color::rgba(0.0, 0.0, 0.0, 0.055)
    };
    let fg = if selected {
        if dark { Color::rgba(0.98, 0.98, 1.0, 1.0) } else { Color::rgba(0.06, 0.08, 0.12, 1.0) }
    } else if dark {
        Color::rgba(0.84, 0.86, 0.92, 0.92)
    } else {
        Color::rgba(0.22, 0.24, 0.30, 0.95)
    };

    let indicator = box_view()
        .width(3.0)
        .height(16.0)
        .rounded(1.5)
        .background(if selected { accent } else { Color::rgba(0.0, 0.0, 0.0, 0.0) });

    HStack::new(9.0)
        .push(indicator)
        .push(Text::new(glyph).font_size(12.0).foreground(if selected { accent } else { fg }))
        .push(Text::new(label).font_size(12.0).foreground(fg))
        .push(spacer())
        .align_items(CrossAlign::Center)
        .pad_xy(8.0, 8.0)
        .rounded(6.0)
        .background(if selected { sel_bg } else { Color::rgba(0.0, 0.0, 0.0, 0.0) })
        .hover_style(HoverStyle {
            background: Some(if dark { [1.0, 1.0, 1.0, 0.05] } else { [0.0, 0.0, 0.0, 0.04] }),
            transition_secs: Some(0.14),
            ..HoverStyle::default()
        })
        .role(SemanticsRoleTag::Tab)
        .a11y_label(label)
        .on_click(on_click)
}

/// Authentic Windows 11 Settings `Expander` Mica card with subtle elevation, chevron button, and collapsible body.
pub fn fluent_expander<V: View + 'static>(
    theme: &ThemeTokens,
    title: &str,
    subtitle: &str,
    expanded: bool,
    on_toggle: impl FnMut() + 'static,
    content: V,
) -> impl View {
    let dark = is_dark(theme);
    let bg = if dark {
        Color::rgba(0.13, 0.14, 0.18, 0.86)
    } else {
        Color::rgba(0.99, 0.99, 1.0, 0.95)
    };
    let fg = if dark { Color::rgba(0.96, 0.97, 1.0, 1.0) } else { Color::rgba(0.10, 0.11, 0.14, 1.0) };
    let muted = if dark { Color::rgba(0.62, 0.65, 0.72, 1.0) } else { Color::rgba(0.42, 0.44, 0.50, 1.0) };

    let chev_btn = HStack::new(0.0)
        .push(Text::new(if expanded { "⌃" } else { "⌄" }).font_size(13.0).foreground(muted))
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .width(28.0)
        .height(28.0)
        .rounded(6.0)
        .background(if dark { Color::rgba(1.0, 1.0, 1.0, 0.04) } else { Color::rgba(0.0, 0.0, 0.0, 0.04) });

    let header = HStack::new(10.0)
        .push(
            VStack::new(2.0)
                .push(Text::new(title).font_size(12.5).bold().foreground(fg))
                .push(Text::new(subtitle).font_size(10.5).foreground(muted)),
        )
        .push(spacer())
        .push(chev_btn)
        .align_items(CrossAlign::Center)
        .pad_xy(14.0, 11.0)
        .rounded(8.0)
        .hover_style(HoverStyle {
            background: Some(if dark { [1.0, 1.0, 1.0, 0.035] } else { [0.0, 0.0, 0.0, 0.03] }),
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
            .push(VStack::new(8.0).push(content).padding(12.0));
    }

    card.rounded(9.0)
        .background(bg)
        .frosted_glass(14.0)
        .border(1.0, if dark { [1.0, 1.0, 1.0, 0.05] } else { [0.0, 0.0, 0.0, 0.06] })
        .shadow(16.0, [0.0, 0.0, 0.0, if dark { 0.30 } else { 0.07 }])
}
