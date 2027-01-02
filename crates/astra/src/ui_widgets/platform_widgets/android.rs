//! Composable Android Material 3 (Material You) app widgets built on Astra's declarative `View` tree.

use crate::ui::{box_view, spacer};
use astra_style_layout::{Color, ThemeMode, ThemeTokens};
use astra_widgets::{
    CrossAlign, HStack, HoverStyle, MainJustify, SemanticsRoleTag, Text, VStack, View, ViewExt,
};

const fn is_dark(theme: &ThemeTokens) -> bool {
    matches!(theme.mode, ThemeMode::Dark)
}

/// Authentic Material 3 Expressive toggle switch (outlined muted track when off, bold tonal fill + large thumb when on).
pub fn material_switch(
    theme: &ThemeTokens,
    on: bool,
    on_toggle: impl FnMut() + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let track_bg = if on {
        if dark { Color::rgba(0.66, 0.78, 0.98, 1.0) } else { Color::rgba(0.11, 0.42, 0.88, 1.0) }
    } else if dark {
        Color::rgba(0.20, 0.21, 0.26, 1.0)
    } else {
        Color::rgba(0.90, 0.91, 0.94, 1.0)
    };
    let track_border = if on {
        [0.0, 0.0, 0.0, 0.0]
    } else if dark {
        [0.56, 0.58, 0.65, 1.0]
    } else {
        [0.46, 0.48, 0.54, 1.0]
    };
    let thumb_size = if on { 22.0 } else { 15.0 };
    let thumb_col = if on {
        if dark { Color::rgba(0.05, 0.16, 0.36, 1.0) } else { Color::rgba(1.0, 1.0, 1.0, 1.0) }
    } else if dark {
        Color::rgba(0.58, 0.60, 0.68, 1.0)
    } else {
        Color::rgba(0.46, 0.48, 0.54, 1.0)
    };

    let thumb = box_view()
        .width(thumb_size)
        .height(thumb_size)
        .rounded(thumb_size * 0.5)
        .background(thumb_col);

    HStack::new(0.0)
        .push(thumb)
        .align_items(CrossAlign::Center)
        .justify_content(if on { MainJustify::End } else { MainJustify::Start })
        .pad_xy(if on { 3.0 } else { 6.0 }, 3.0)
        .width(50.0)
        .height(28.0)
        .rounded(14.0)
        .background(track_bg)
        .border(if on { 0.0 } else { 1.6 }, track_border)
        .role(SemanticsRoleTag::Switch)
        .a11y_label(if on { "Material Switch On" } else { "Material Switch Off" })
        .on_click(on_toggle)
}

/// Authentic Material 3 Filter Chip (`8px` radius, outlined when idle, tonal filled with check when selected).
pub fn material_filter_chip(
    theme: &ThemeTokens,
    label: &str,
    selected: bool,
    on_click: impl FnMut() + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let bg = if selected {
        if dark { Color::rgba(0.24, 0.32, 0.48, 1.0) } else { Color::rgba(0.84, 0.90, 1.0, 1.0) }
    } else {
        Color::rgba(0.0, 0.0, 0.0, 0.0)
    };
    let fg = if selected {
        if dark { Color::rgba(0.88, 0.93, 1.0, 1.0) } else { Color::rgba(0.06, 0.20, 0.46, 1.0) }
    } else if dark {
        Color::rgba(0.82, 0.85, 0.92, 0.95)
    } else {
        Color::rgba(0.24, 0.26, 0.32, 0.95)
    };
    let border_col = if selected {
        [0.0, 0.0, 0.0, 0.0]
    } else if dark {
        [0.44, 0.47, 0.56, 0.78]
    } else {
        [0.54, 0.56, 0.62, 0.80]
    };

    let display = if selected {
        format!("✓ {label}")
    } else {
        label.to_string()
    };

    HStack::new(0.0)
        .push(Text::new(display).font_size(11.5).foreground(fg))
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .pad_xy(11.0, 6.0)
        .rounded(8.0)
        .background(bg)
        .border(if selected { 0.0 } else { 1.0 }, border_col)
        .hover_style(HoverStyle {
            background: Some(if dark { [0.30, 0.38, 0.55, 0.95] } else { [0.76, 0.85, 0.98, 0.95] }),
            transition_secs: Some(0.14),
            ..HoverStyle::default()
        })
        .role(SemanticsRoleTag::Button)
        .a11y_label(label)
        .on_click(on_click)
}

/// Authentic Material 3 Extended Squircle Floating Action Button (`16px` radius, tonal primary container).
pub fn material_fab(
    theme: &ThemeTokens,
    label: &str,
    on_click: impl FnMut() + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let bg = if dark {
        Color::rgba(0.66, 0.78, 0.98, 1.0)
    } else {
        Color::rgba(0.82, 0.89, 1.0, 1.0)
    };
    let fg = Color::rgba(0.04, 0.14, 0.34, 1.0);

    HStack::new(8.0)
        .push(Text::new("+").font_size(15.0).bold().foreground(fg))
        .push(Text::new(label).font_size(12.5).bold().foreground(fg))
        .align_items(CrossAlign::Center)
        .pad_xy(18.0, 12.0)
        .rounded(16.0)
        .background(bg)
        .shadow(16.0, [0.0, 0.0, 0.0, if dark { 0.44 } else { 0.18 }])
        .hover_style(HoverStyle {
            background: Some([0.74, 0.84, 1.0, 1.0]),
            transition_secs: Some(0.14),
            ..HoverStyle::default()
        })
        .role(SemanticsRoleTag::Button)
        .a11y_label(label)
        .on_click(on_click)
}

/// Authentic Material 3 inverse-surface Snackbar with inverse-primary action text.
pub fn material_snackbar(
    theme: &ThemeTokens,
    message: &str,
    action_label: &str,
    on_action: impl FnMut() + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let bg = if dark {
        Color::rgba(0.90, 0.91, 0.94, 1.0)
    } else {
        Color::rgba(0.18, 0.19, 0.22, 1.0)
    };
    let fg = if dark {
        Color::rgba(0.11, 0.12, 0.15, 1.0)
    } else {
        Color::rgba(0.95, 0.96, 0.98, 1.0)
    };
    let action_fg = if dark {
        Color::rgba(0.08, 0.36, 0.84, 1.0)
    } else {
        Color::rgba(0.66, 0.78, 0.98, 1.0)
    };

    let action = HStack::new(0.0)
        .push(Text::new(action_label).font_size(12.0).bold().foreground(action_fg))
        .align_items(CrossAlign::Center)
        .pad_xy(8.0, 4.0)
        .rounded(6.0)
        .hover_style(HoverStyle {
            background: Some([0.10, 0.38, 0.84, 0.12]),
            transition_secs: Some(0.14),
            ..HoverStyle::default()
        })
        .role(SemanticsRoleTag::Button)
        .a11y_label(action_label)
        .on_click(on_action);

    HStack::new(10.0)
        .push(Text::new(message).font_size(11.8).foreground(fg))
        .push(spacer())
        .push(action)
        .align_items(CrossAlign::Center)
        .pad_xy(14.0, 10.0)
        .rounded(10.0)
        .background(bg)
        .shadow(14.0, [0.0, 0.0, 0.0, 0.32])
}

/// Authentic Material 3 bottom Navigation Bar with active tonal pill indicator.
pub fn material_nav_bar(
    theme: &ThemeTokens,
    destinations: &[&str],
    selected: usize,
    mut on_select: impl FnMut(usize) + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let bar_bg = if dark {
        Color::rgba(0.12, 0.13, 0.17, 0.94)
    } else {
        Color::rgba(0.95, 0.96, 0.99, 0.98)
    };
    let pill_bg = if dark {
        Color::rgba(0.24, 0.32, 0.48, 1.0)
    } else {
        Color::rgba(0.82, 0.89, 1.0, 1.0)
    };
    let active_fg = if dark {
        Color::rgba(0.95, 0.97, 1.0, 1.0)
    } else {
        Color::rgba(0.06, 0.16, 0.36, 1.0)
    };
    let idle_fg = if dark {
        Color::rgba(0.66, 0.69, 0.76, 0.92)
    } else {
        Color::rgba(0.40, 0.42, 0.48, 0.95)
    };

    let shared_cb = std::rc::Rc::new(std::cell::RefCell::new(move |idx: usize| on_select(idx)));
    let mut row = HStack::new(6.0);
    for (i, &lbl) in destinations.iter().enumerate() {
        let is_sel = i == selected;
        let cb = std::rc::Rc::clone(&shared_cb);
        let pill = HStack::new(0.0)
            .push(
                box_view()
                    .width(7.0)
                    .height(7.0)
                    .rounded(3.5)
                    .background(if is_sel { active_fg } else { idle_fg }),
            )
            .align_items(CrossAlign::Center)
            .justify_content(MainJustify::Center)
            .width(52.0)
            .height(24.0)
            .rounded(12.0)
            .background(if is_sel { pill_bg } else { Color::rgba(0.0, 0.0, 0.0, 0.0) });

        let tab = VStack::new(4.0)
            .push(pill)
            .push(Text::new(lbl).font_size(10.5).foreground(if is_sel { active_fg } else { idle_fg }))
            .align_items(CrossAlign::Center)
            .pad_xy(12.0, 6.0)
            .rounded(12.0)
            .hover_style(HoverStyle {
                background: Some(if dark { [1.0, 1.0, 1.0, 0.05] } else { [0.0, 0.0, 0.0, 0.04] }),
                transition_secs: Some(0.14),
                ..HoverStyle::default()
            })
            .role(SemanticsRoleTag::Tab)
            .a11y_label(lbl)
            .on_click(move || (cb.borrow_mut())(i));
        row = row.push(tab);
    }

    row.justify_content(MainJustify::SpaceAround)
        .pad_xy(8.0, 6.0)
        .rounded(16.0)
        .background(bar_bg)
        .shadow(12.0, [0.0, 0.0, 0.0, if dark { 0.30 } else { 0.08 }])
}
