//! Live Demo: Composable Native OS App Widgets (iOS, Android Material 3, macOS Sequoia, Windows 11 Fluent 2)
//! built with Astra's real declarative `View` tree, GPU Liquid Glass (`frosted_glass`),
//! gradients, hover states, and live Light/Dark mode switching.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_platform_widgets`

use astra::prelude::*;
use astra::ui_widgets::platform_widgets::{
    cupertino_badged_row, cupertino_inset_group, cupertino_pill_button,
    cupertino_segmented_control, cupertino_sheet_card, cupertino_toggle, fluent_accent_button,
    fluent_expander, fluent_info_bar, fluent_nav_item_glyph, fluent_toggle_switch,
    macos_disclosure_group, macos_popover_card, macos_sidebar_item, macos_window_header,
    material_fab, material_filter_chip, material_nav_bar, material_snackbar, material_switch,
    FluentInfoSeverity,
};
use astra_app::{run_app, AppConfig};

fn main() {
    let dark_mode = signal(true);

    // iOS state
    let ios_wifi = signal(true);
    let ios_handoff = signal(false);
    let ios_seg = signal(1_usize);
    let ios_status = signal("Sheet ready".to_string());

    // Android Material 3 state
    let m3_sync = signal(true);
    let m3_chip_photos = signal(true);
    let m3_chip_docs = signal(false);
    let m3_chip_offline = signal(true);
    let m3_nav = signal(0_usize);
    let m3_snack = signal("3 files synced to Drive".to_string());

    // macOS state
    let mac_sidebar = signal(0_usize);
    let mac_disclosed = signal(true);

    // Windows 11 state
    let win_nav = signal(1_usize);
    let win_expander = signal(true);
    let win_mica = signal(true);
    let win_updates = signal(true);

    let cfg = AppConfig::default()
        .title("Astra UI — Native iOS, Android, macOS & Windows 11 App Widgets")
        .size(1180.0, 620.0);

    run_app(cfg, move || {
        let dark = dark_mode.get();
        let theme = if dark { ThemeTokens::dark() } else { ThemeTokens::light() };
        let fg = if dark { Color::rgba(0.96, 0.97, 1.0, 1.0) } else { Color::rgba(0.09, 0.10, 0.14, 1.0) };
        let muted = if dark { Color::rgba(0.66, 0.70, 0.78, 1.0) } else { Color::rgba(0.38, 0.41, 0.48, 1.0) };

        // Subtle rich studio gradient backdrop so GPU Liquid Glass actually blurs real color behind cards!
        let backdrop = ZStack::new()
            .push(linear_gradient_fill(
                135.0,
                if dark { [0.05, 0.06, 0.11, 1.0] } else { [0.92, 0.94, 0.99, 1.0] },
                if dark { [0.09, 0.07, 0.14, 1.0] } else { [0.96, 0.93, 0.98, 1.0] },
            ))
            .push(radial_glow_fill(
                if dark { [0.16, 0.34, 0.68, 0.24] } else { [0.46, 0.66, 0.98, 0.22] },
                [0.0, 0.0, 0.0, 0.0],
            ));

        // 1. iOS / iPadOS column
        let ios_group = cupertino_inset_group(
            &theme,
            "Connectivity",
            VStack::new(0.0)
                .push(cupertino_badged_row(
                    &theme,
                    "W",
                    Color::rgba(0.04, 0.52, 1.0, 1.0),
                    "Wi-Fi",
                    Some("Studio 6E"),
                    cupertino_toggle(&theme, ios_wifi.get(), move || ios_wifi.set(!ios_wifi.get())),
                ))
                .push(divider())
                .push(cupertino_badged_row(
                    &theme,
                    "H",
                    Color::rgba(0.35, 0.34, 0.84, 1.0),
                    "Handoff",
                    Some("Mac & iPad"),
                    cupertino_toggle(&theme, ios_handoff.get(), move || ios_handoff.set(!ios_handoff.get())),
                )),
        );

        let ios_col = VStack::new(12.0)
            .push(txt!("iOS / iPadOS").font_size(14.5).bold().foreground(fg))
            .push(cupertino_segmented_control(
                &theme,
                &["Day", "Week", "Month"],
                ios_seg.get(),
                move |idx| ios_seg.set(idx),
            ))
            .push(ios_group)
            .push(cupertino_sheet_card(
                &theme,
                "AirDrop Ready",
                &ios_status.get(),
                VStack::new(8.0)
                    .push(
                        txt!("Share directly with nearby Apple devices over peer-to-peer Wi-Fi.")
                            .font_size(11.0)
                            .foreground(muted),
                    )
                    .push(cupertino_pill_button(&theme, "Share Now", true, move || {
                        ios_status.set("Sent to MacBook Pro".into())
                    }))
                    .push(cupertino_pill_button(&theme, "Not Now", false, move || {
                        ios_status.set("Dismissed".into())
                    })),
            ))
            .width(268.0);

        // 2. Android Material 3 column
        let m3_col = VStack::new(12.0)
            .push(txt!("Android (Material 3)").font_size(14.5).bold().foreground(fg))
            .push(
                HStack::new(10.0)
                    .push(txt!("Auto-Sync").font_size(12.5).foreground(fg))
                    .push(spacer())
                    .push(material_switch(&theme, m3_sync.get(), move || m3_sync.set(!m3_sync.get())))
                    .align_items(CrossAlign::Center)
                    .pad_xy(14.0, 10.0)
                    .rounded(14.0)
                    .background(if dark { Color::rgba(0.14, 0.15, 0.19, 0.90) } else { Color::rgba(1.0, 1.0, 1.0, 0.92) }),
            )
            .push(
                HStack::new(8.0)
                    .push(material_filter_chip(&theme, "Photos", m3_chip_photos.get(), move || {
                        m3_chip_photos.set(!m3_chip_photos.get())
                    }))
                    .push(material_filter_chip(&theme, "Docs", m3_chip_docs.get(), move || {
                        m3_chip_docs.set(!m3_chip_docs.get())
                    }))
                    .push(material_filter_chip(&theme, "Offline", m3_chip_offline.get(), move || {
                        m3_chip_offline.set(!m3_chip_offline.get())
                    })),
            )
            .push(
                HStack::new(0.0)
                    .push(spacer())
                    .push(material_fab(&theme, "New Note", move || {
                        m3_snack.set("Created new draft note".into())
                    })),
            )
            .push(material_snackbar(
                &theme,
                &m3_snack.get(),
                "Undo",
                move || m3_snack.set("Action undone".into()),
            ))
            .push(material_nav_bar(
                &theme,
                &["Home", "Search", "Library"],
                m3_nav.get(),
                move |idx| m3_nav.set(idx),
            ))
            .width(268.0);

        // 3. macOS Sequoia column
        let mac_sidebar_card = VStack::new(4.0)
            .push(macos_sidebar_item(&theme, "Inbox", Some("12"), mac_sidebar.get() == 0, move || mac_sidebar.set(0)))
            .push(macos_sidebar_item(&theme, "Starred", Some("3"), mac_sidebar.get() == 1, move || mac_sidebar.set(1)))
            .push(macos_sidebar_item(&theme, "Archive", None, mac_sidebar.get() == 2, move || mac_sidebar.set(2)))
            .padding(8.0)
            .rounded(12.0)
            .background(if dark { Color::rgba(0.13, 0.14, 0.18, 0.80) } else { Color::rgba(0.97, 0.98, 1.0, 0.88) })
            .frosted_glass(16.0)
            .border(1.0, if dark { [1.0, 1.0, 1.0, 0.09] } else { [0.0, 0.0, 0.0, 0.07] });

        let mac_col = VStack::new(12.0)
            .push(txt!("macOS Sequoia").font_size(14.5).bold().foreground(fg))
            .push(macos_window_header(&theme, "Astra Inspector", "main.rs — Edited"))
            .push(mac_sidebar_card)
            .push(macos_disclosure_group(
                &theme,
                "Appearance",
                mac_disclosed.get(),
                move || mac_disclosed.set(!mac_disclosed.get()),
                VStack::new(4.0)
                    .push(txt!("Material: Liquid Glass (Kawase)").font_size(11.5).foreground(fg))
                    .push(txt!("Vibrancy: Adaptive Dark/Light").font_size(11.0).foreground(muted)),
            ))
            .push(macos_popover_card(
                &theme,
                "Floating Popover",
                txt!("True GPU frosted blur over the studio backdrop with specular border.")
                    .font_size(11.0)
                    .foreground(muted),
            ))
            .width(260.0);

        // 4. Windows 11 Fluent 2 column
        let win_nav_card = VStack::new(3.0)
            .push(fluent_nav_item_glyph(&theme, "⚙", "System", win_nav.get() == 0, move || win_nav.set(0)))
            .push(fluent_nav_item_glyph(&theme, "◈", "Personalization", win_nav.get() == 1, move || win_nav.set(1)))
            .push(fluent_nav_item_glyph(&theme, "◉", "Privacy & security", win_nav.get() == 2, move || win_nav.set(2)))
            .padding(6.0)
            .rounded(9.0)
            .background(if dark { Color::rgba(0.12, 0.13, 0.17, 0.86) } else { Color::rgba(0.99, 0.99, 1.0, 0.95) })
            .frosted_glass(14.0)
            .border(1.0, if dark { [1.0, 1.0, 1.0, 0.05] } else { [0.0, 0.0, 0.0, 0.06] })
            .shadow(14.0, [0.0, 0.0, 0.0, if dark { 0.28 } else { 0.06 }]);

        let win_col = VStack::new(12.0)
            .push(txt!("Windows 11 (Fluent 2)").font_size(14.5).bold().foreground(fg))
            .push(fluent_info_bar(
                &theme,
                if win_updates.get() { FluentInfoSeverity::Success } else { FluentInfoSeverity::Informational },
                if win_updates.get() { "Up to date" } else { "Update paused" },
                "All security patches installed.",
                if win_updates.get() { "Pause" } else { "Resume" },
                move || win_updates.set(!win_updates.get()),
            ))
            .push(win_nav_card)
            .push(fluent_expander(
                &theme,
                "Backdrop & Mica",
                "Hardware transparency & elevation",
                win_expander.get(),
                move || win_expander.set(!win_expander.get()),
                VStack::new(8.0)
                    .push(fluent_toggle_switch(&theme, "Mica Material", win_mica.get(), move || {
                        win_mica.set(!win_mica.get())
                    }))
                    .push(
                        HStack::new(0.0)
                            .push(spacer())
                            .push(fluent_accent_button(&theme, "Apply Theme", move || {
                                win_updates.set(true)
                            })),
                    ),
            ))
            .width(276.0);

        let theme_btn = HStack::new(0.0)
            .push(
                txt!("{}", if dark { "Switch to Light Mode" } else { "Switch to Dark Mode" })
                    .font_size(11.5)
                    .foreground(fg),
            )
            .align_items(CrossAlign::Center)
            .pad_xy(14.0, 8.0)
            .rounded(8.0)
            .background(if dark { Color::rgba(1.0, 1.0, 1.0, 0.09) } else { Color::rgba(0.0, 0.0, 0.0, 0.07) })
            .border(1.0, if dark { [1.0, 1.0, 1.0, 0.14] } else { [0.0, 0.0, 0.0, 0.10] })
            .hover_style(astra_widgets::HoverStyle {
                background: Some(if dark { [1.0, 1.0, 1.0, 0.16] } else { [0.0, 0.0, 0.0, 0.12] }),
                transition_secs: Some(0.14),
                ..astra_widgets::HoverStyle::default()
            })
            .role(SemanticsRoleTag::Button)
            .a11y_label("Toggle Theme")
            .on_click(move || dark_mode.set(!dark_mode.get()));

        let content = VStack::new(18.0)
            .push(
                HStack::new(12.0)
                    .push(
                        VStack::new(2.0)
                            .push(txt!("Cross-Platform Native App Widgets").font_size(20.0).bold().foreground(fg))
                            .push(txt!("Composable Astra Views with GPU Liquid Glass, tonal elevation, hover states & Light/Dark themes").font_size(11.5).foreground(muted)),
                    )
                    .push(spacer())
                    .push(theme_btn)
                    .align_items(CrossAlign::Center),
            )
            .push(
                HStack::new(16.0)
                    .push(ios_col)
                    .push(m3_col)
                    .push(mac_col)
                    .push(win_col),
            )
            .padding(22.0)
            .fill_max_size();

        ZStack::new()
            .push(backdrop)
            .push(content)
            .fill_max_size()
    })
}
