//! Composable, theme-aware native app widgets inspired by **iOS**, **Android (Material 3)**,
//! **macOS**, and **Windows 11 (Fluent 2)** — built entirely from Astra's real declarative
//! `View` tree with GPU Liquid Glass (`frosted_glass`), shadows, hover states, and Light/Dark support.
//!
//! - **iOS**: `cupertino_toggle`, `cupertino_segmented_control`, `cupertino_inset_group`,
//!   `cupertino_list_row`, `cupertino_sheet_card`, `cupertino_alert_dialog`
//! - **Android (Material 3)**: `material_switch`, `material_filter_chip`, `material_fab`,
//!   `material_snackbar`, `material_nav_bar`
//! - **macOS**: `macos_window_header`, `macos_sidebar_item`, `macos_disclosure_group`,
//!   `macos_popover_card`
//! - **Windows 11 (Fluent 2)**: `fluent_toggle_switch`, `fluent_info_bar`,
//!   `fluent_nav_item`, `fluent_expander`

mod android;
mod ios;
mod macos;
mod windows;

pub use android::{
    material_fab, material_filter_chip, material_nav_bar, material_snackbar, material_switch,
};
pub use ios::{
    cupertino_alert_dialog, cupertino_badged_row, cupertino_icon_badge, cupertino_inset_group,
    cupertino_list_row, cupertino_pill_button, cupertino_segmented_control, cupertino_sheet_card,
    cupertino_toggle,
};
pub use macos::{
    macos_disclosure_group, macos_popover_card, macos_sidebar_item, macos_window_header,
};
pub use windows::{
    fluent_accent_button, fluent_expander, fluent_info_bar, fluent_nav_item,
    fluent_nav_item_glyph, fluent_toggle_switch, FluentInfoSeverity,
};

#[cfg(test)]
mod tests {
    use super::*;
    use astra_style_layout::ThemeTokens;
    use astra_widgets::{Text, View};

    #[test]
    fn composable_platform_widgets_build_valid_view_trees() {
        let dark = ThemeTokens::dark();
        let light = ThemeTokens::light();
        for theme in [&dark, &light] {
            let mut next_id = 1;
            let _ = cupertino_toggle(theme, true, || {}).into_node(&mut next_id);
            let _ = cupertino_segmented_control(theme, &["Day", "Week"], 0, |_| {}).into_node(&mut next_id);
            let _ = cupertino_sheet_card(theme, "Share", "AirDrop nearby", Text::new("Body")).into_node(&mut next_id);
            let _ = cupertino_alert_dialog(theme, "Delete?", "Cannot undo.", "Cancel", "Delete", || {}, || {}).into_node(&mut next_id);
            let _ = material_switch(theme, true, || {}).into_node(&mut next_id);
            let _ = material_filter_chip(theme, "Active", true, || {}).into_node(&mut next_id);
            let _ = material_fab(theme, "Compose", || {}).into_node(&mut next_id);
            let _ = material_snackbar(theme, "Archived", "Undo", || {}).into_node(&mut next_id);
            let _ = material_nav_bar(theme, &["Home", "Search"], 0, |_| {}).into_node(&mut next_id);
            let _ = macos_window_header(theme, "Inspector", "Document.rs").into_node(&mut next_id);
            let _ = macos_sidebar_item(theme, "Inbox", Some("4"), true, || {}).into_node(&mut next_id);
            let _ = macos_disclosure_group(theme, "Appearance", true, || {}, Text::new("Row")).into_node(&mut next_id);
            let _ = macos_popover_card(theme, "Quick Info", Text::new("Details")).into_node(&mut next_id);
            let _ = fluent_toggle_switch(theme, "Dark Mode", true, || {}).into_node(&mut next_id);
            let _ = fluent_info_bar(theme, FluentInfoSeverity::Success, "Synced", "Up to date.", "Dismiss", || {}).into_node(&mut next_id);
            let _ = fluent_nav_item(theme, "Settings", true, || {}).into_node(&mut next_id);
            let _ = fluent_expander(theme, "Privacy", "Telemetry off", true, || {}, Text::new("Body")).into_node(&mut next_id);
            assert!(next_id > 50);
        }
    }
}
