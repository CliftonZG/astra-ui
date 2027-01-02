//! Composable iOS / iPadOS app widgets built on Astra's declarative `View` tree & Liquid Glass.

use crate::ui::{box_view, divider, spacer};
use astra_style_layout::{Color, ThemeMode, ThemeTokens};
use astra_widgets::{
    CrossAlign, HStack, HoverStyle, MainJustify, SemanticsRoleTag, Text, TextAlignMode, VStack,
    View, ViewExt,
};

const fn is_dark(theme: &ThemeTokens) -> bool {
    matches!(theme.mode, ThemeMode::Dark)
}

/// Authentic iOS pill toggle switch (`50×30` Apple proportion, `#30D158` green, floating white thumb).
pub fn cupertino_toggle(
    theme: &ThemeTokens,
    on: bool,
    on_toggle: impl FnMut() + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let track = if on {
        Color::rgba(0.19, 0.82, 0.35, 1.0)
    } else if dark {
        Color::rgba(0.22, 0.22, 0.25, 1.0)
    } else {
        Color::rgba(0.84, 0.84, 0.87, 1.0)
    };
    let thumb = box_view()
        .width(24.0)
        .height(24.0)
        .rounded(12.0)
        .background(Color::rgba(1.0, 1.0, 1.0, 1.0))
        .shadow(5.0, [0.0, 0.0, 0.0, 0.30]);

    HStack::new(0.0)
        .push(thumb)
        .align_items(CrossAlign::Center)
        .justify_content(if on { MainJustify::End } else { MainJustify::Start })
        .pad(3.0)
        .width(50.0)
        .height(30.0)
        .rounded(15.0)
        .background(track)
        .role(SemanticsRoleTag::Switch)
        .a11y_label(if on { "Toggle On" } else { "Toggle Off" })
        .on_click(on_toggle)
}

/// Authentic full-width iOS segmented control pill with elevated active thumb and subtle dividers.
pub fn cupertino_segmented_control(
    theme: &ThemeTokens,
    segments: &[&str],
    selected: usize,
    mut on_select: impl FnMut(usize) + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let tray_bg = if dark {
        Color::rgba(0.11, 0.12, 0.15, 0.90)
    } else {
        Color::rgba(0.89, 0.90, 0.93, 0.96)
    };
    let active_bg = if dark {
        Color::rgba(0.26, 0.27, 0.31, 1.0)
    } else {
        Color::rgba(1.0, 1.0, 1.0, 1.0)
    };
    let active_fg = if dark {
        Color::rgba(1.0, 1.0, 1.0, 1.0)
    } else {
        Color::rgba(0.07, 0.08, 0.11, 1.0)
    };
    let idle_fg = if dark {
        Color::rgba(0.68, 0.70, 0.77, 0.92)
    } else {
        Color::rgba(0.32, 0.34, 0.40, 0.95)
    };

    let shared_cb = std::rc::Rc::new(std::cell::RefCell::new(move |idx: usize| on_select(idx)));
    let mut row = HStack::new(2.0);
    for (i, &label) in segments.iter().enumerate() {
        let is_sel = i == selected;
        let cb = std::rc::Rc::clone(&shared_cb);
        let hover_bg: [f32; 4] = if is_sel {
            active_bg.into()
        } else if dark {
            [1.0, 1.0, 1.0, 0.05]
        } else {
            [0.0, 0.0, 0.0, 0.04]
        };
        let item = HStack::new(0.0)
            .push(
                Text::new(label)
                    .font_size(11.5)
                    .foreground(if is_sel { active_fg } else { idle_fg })
                    .text_align(TextAlignMode::Center),
            )
            .align_items(CrossAlign::Center)
            .justify_content(MainJustify::Center)
            .pad_xy(10.0, 7.0)
            .flex_grow(1.0)
            .rounded(7.5)
            .background(if is_sel { active_bg } else { Color::rgba(0.0, 0.0, 0.0, 0.0) })
            .shadow(if is_sel { 4.0 } else { 0.0 }, [0.0, 0.0, 0.0, if dark { 0.32 } else { 0.10 }])
            .hover_style(HoverStyle {
                background: Some(hover_bg),
                transition_secs: Some(0.14),
                ..HoverStyle::default()
            })
            .role(SemanticsRoleTag::Tab)
            .a11y_label(label)
            .on_click(move || (cb.borrow_mut())(i));
        row = row.push(item);
    }

    row.pad(3.0)
        .rounded(10.0)
        .background(tray_bg)
}

/// Iconic iOS Settings squircle color badge (`28×28`, `7px` radius) placed on the left of list rows.
pub fn cupertino_icon_badge(glyph: &str, bg: Color) -> impl View {
    HStack::new(0.0)
        .push(Text::new(glyph).font_size(12.5).bold().foreground(Color::rgba(1.0, 1.0, 1.0, 1.0)))
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .width(28.0)
        .height(28.0)
        .rounded(7.0)
        .background(bg)
}

/// A single row inside an iOS Settings inset grouped card (`title`, optional subtitle & trailing control).
pub fn cupertino_list_row<T: View + 'static>(
    theme: &ThemeTokens,
    title: &str,
    subtitle: Option<&str>,
    trailing: T,
) -> impl View {
    let dark = is_dark(theme);
    let fg = if dark { Color::rgba(0.96, 0.96, 0.99, 1.0) } else { Color::rgba(0.08, 0.09, 0.12, 1.0) };
    let muted = if dark { Color::rgba(0.58, 0.60, 0.67, 1.0) } else { Color::rgba(0.42, 0.44, 0.50, 1.0) };

    let mut left = VStack::new(1.5).push(Text::new(title).font_size(12.5).foreground(fg));
    if let Some(sub) = subtitle {
        left = left.push(Text::new(sub).font_size(10.5).foreground(muted));
    }

    HStack::new(10.0)
        .push(left)
        .push(spacer())
        .push(trailing)
        .align_items(CrossAlign::Center)
        .pad_xy(14.0, 10.0)
}

/// iOS Settings list row with a leading squircle icon badge, title, optional subtitle, and trailing control.
pub fn cupertino_badged_row<T: View + 'static>(
    theme: &ThemeTokens,
    glyph: &str,
    badge_bg: Color,
    title: &str,
    subtitle: Option<&str>,
    trailing: T,
) -> impl View {
    let dark = is_dark(theme);
    let fg = if dark { Color::rgba(0.96, 0.96, 0.99, 1.0) } else { Color::rgba(0.08, 0.09, 0.12, 1.0) };
    let muted = if dark { Color::rgba(0.58, 0.60, 0.67, 1.0) } else { Color::rgba(0.42, 0.44, 0.50, 1.0) };

    let mut left = VStack::new(1.5).push(Text::new(title).font_size(12.5).foreground(fg));
    if let Some(sub) = subtitle {
        left = left.push(Text::new(sub).font_size(10.5).foreground(muted));
    }

    HStack::new(11.0)
        .push(cupertino_icon_badge(glyph, badge_bg))
        .push(left)
        .push(spacer())
        .push(trailing)
        .align_items(CrossAlign::Center)
        .pad_xy(13.0, 10.0)
}

/// Authentic iOS Settings inset grouped section (pure Apple `#1C1C1E` surface depth, zero harsh outline).
pub fn cupertino_inset_group<V: View + 'static>(
    theme: &ThemeTokens,
    header: &str,
    content: V,
) -> impl View {
    let dark = is_dark(theme);
    let card_bg = if dark {
        Color::rgba(0.11, 0.12, 0.15, 0.86)
    } else {
        Color::rgba(1.0, 1.0, 1.0, 0.94)
    };
    let hdr_col = if dark {
        Color::rgba(0.56, 0.59, 0.66, 0.95)
    } else {
        Color::rgba(0.42, 0.44, 0.50, 0.95)
    };

    VStack::new(6.0)
        .push(
            Text::new(header.to_uppercase())
                .font_size(10.0)
                .foreground(hdr_col)
                .pad_xy(12.0, 0.0),
        )
        .push(
            VStack::new(0.0)
                .push(content)
                .rounded(14.0)
                .background(card_bg)
                .frosted_glass(16.0)
                .border(1.0, if dark { [1.0, 1.0, 1.0, 0.045] } else { [0.0, 0.0, 0.0, 0.05] })
                .shadow(16.0, [0.0, 0.0, 0.0, if dark { 0.34 } else { 0.08 }]),
        )
}

/// Authentic iOS Liquid Glass bottom sheet card with centered grabber and native Apple Blue primary CTA.
pub fn cupertino_sheet_card<V: View + 'static>(
    theme: &ThemeTokens,
    title: &str,
    subtitle: &str,
    body: V,
) -> impl View {
    let dark = is_dark(theme);
    let bg = if dark {
        Color::rgba(0.11, 0.12, 0.17, 0.72)
    } else {
        Color::rgba(0.99, 0.99, 1.0, 0.86)
    };
    let fg = if dark { Color::rgba(0.97, 0.98, 1.0, 1.0) } else { Color::rgba(0.08, 0.09, 0.12, 1.0) };
    let muted = if dark { Color::rgba(0.62, 0.66, 0.74, 1.0) } else { Color::rgba(0.42, 0.45, 0.52, 1.0) };
    let grabber = box_view()
        .width(36.0)
        .height(4.5)
        .rounded(2.2)
        .background(if dark { Color::rgba(1.0, 1.0, 1.0, 0.24) } else { Color::rgba(0.0, 0.0, 0.0, 0.18) });

    VStack::new(11.0)
        .push(HStack::new(0.0).push(spacer()).push(grabber).push(spacer()))
        .push(
            VStack::new(2.0)
                .push(Text::new(title).font_size(14.5).bold().foreground(fg))
                .push(Text::new(subtitle).font_size(11.0).foreground(muted)),
        )
        .push(body)
        .padding(16.0)
        .rounded(22.0)
        .background(bg)
        .frosted_glass(24.0)
        .border(1.0, if dark { [1.0, 1.0, 1.0, 0.06] } else { [1.0, 1.0, 1.0, 0.72] })
        .shadow(24.0, [0.0, 0.0, 0.0, if dark { 0.46 } else { 0.14 }])
}

/// Authentic iOS full-width pill action button (`#0A84FF` Apple Blue primary or subtle tinted secondary).
pub fn cupertino_pill_button(
    theme: &ThemeTokens,
    label: &str,
    primary: bool,
    on_click: impl FnMut() + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let bg = if primary {
        if dark { Color::rgba(0.04, 0.52, 1.0, 1.0) } else { Color::rgba(0.0, 0.48, 1.0, 1.0) }
    } else if dark {
        Color::rgba(1.0, 1.0, 1.0, 0.09)
    } else {
        Color::rgba(0.0, 0.0, 0.0, 0.06)
    };
    let fg = if primary || dark {
        Color::rgba(1.0, 1.0, 1.0, 1.0)
    } else {
        Color::rgba(0.08, 0.09, 0.12, 1.0)
    };
    let hover = if primary {
        [0.14, 0.58, 1.0, 1.0]
    } else if dark {
        [1.0, 1.0, 1.0, 0.14]
    } else {
        [0.0, 0.0, 0.0, 0.10]
    };

    HStack::new(0.0)
        .push(spacer())
        .push(Text::new(label).font_size(12.5).bold().foreground(fg))
        .push(spacer())
        .align_items(CrossAlign::Center)
        .pad_xy(14.0, 10.0)
        .fill_width()
        .rounded(12.0)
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

/// Authentic iOS frosted alert dialog with centered copy and balanced 50/50 hairline-divided actions.
#[allow(clippy::too_many_arguments)]
pub fn cupertino_alert_dialog(
    theme: &ThemeTokens,
    title: &str,
    message: &str,
    cancel_label: &str,
    destructive_label: &str,
    on_cancel: impl FnMut() + 'static,
    on_confirm: impl FnMut() + 'static,
) -> impl View {
    let dark = is_dark(theme);
    let bg = if dark {
        Color::rgba(0.15, 0.16, 0.20, 0.84)
    } else {
        Color::rgba(0.97, 0.98, 1.0, 0.92)
    };
    let fg = if dark { Color::rgba(0.98, 0.98, 1.0, 1.0) } else { Color::rgba(0.08, 0.09, 0.12, 1.0) };
    let muted = if dark { Color::rgba(0.70, 0.73, 0.80, 1.0) } else { Color::rgba(0.36, 0.38, 0.44, 1.0) };
    let ios_blue = if dark { Color::rgba(0.16, 0.58, 1.0, 1.0) } else { Color::rgba(0.0, 0.48, 1.0, 1.0) };
    let ios_red = Color::rgba(1.0, 0.30, 0.26, 1.0);
    let v_sep = box_view()
        .width(1.0)
        .height(36.0)
        .background(if dark { Color::rgba(1.0, 1.0, 1.0, 0.08) } else { Color::rgba(0.0, 0.0, 0.0, 0.08) });

    let cancel_btn = HStack::new(0.0)
        .push(Text::new(cancel_label).font_size(12.5).foreground(ios_blue))
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .flex_grow(1.0)
        .pad_xy(10.0, 10.0)
        .hover_style(HoverStyle {
            background: Some(if dark { [1.0, 1.0, 1.0, 0.06] } else { [0.0, 0.0, 0.0, 0.05] }),
            transition_secs: Some(0.14),
            ..HoverStyle::default()
        })
        .role(SemanticsRoleTag::Button)
        .a11y_label(cancel_label)
        .on_click(on_cancel);

    let confirm_btn = HStack::new(0.0)
        .push(Text::new(destructive_label).font_size(12.5).bold().foreground(ios_red))
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .flex_grow(1.0)
        .pad_xy(10.0, 10.0)
        .hover_style(HoverStyle {
            background: Some([1.0, 0.27, 0.23, 0.12]),
            transition_secs: Some(0.14),
            ..HoverStyle::default()
        })
        .role(SemanticsRoleTag::Button)
        .a11y_label(destructive_label)
        .on_click(on_confirm);

    VStack::new(0.0)
        .push(
            VStack::new(4.0)
                .push(Text::new(title).font_size(13.5).bold().foreground(fg))
                .push(Text::new(message).font_size(11.0).foreground(muted))
                .align_items(CrossAlign::Center)
                .pad_xy(16.0, 14.0),
        )
        .push(divider())
        .push(
            HStack::new(0.0)
                .push(cancel_btn)
                .push(v_sep)
                .push(confirm_btn)
                .align_items(CrossAlign::Center),
        )
        .rounded(16.0)
        .background(bg)
        .frosted_glass(22.0)
        .border(1.0, if dark { [1.0, 1.0, 1.0, 0.055] } else { [0.0, 0.0, 0.0, 0.07] })
        .shadow(20.0, [0.0, 0.0, 0.0, if dark { 0.42 } else { 0.12 }])
}
