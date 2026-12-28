//! Open/Closed **System App Pattern Adapters** (`PortingKit` & `ForeignNodeAdapter`).
//!
//! Lets teams port native macOS (`NavigationSplitView`, `Form`), iOS (`List`),
//! Android (`Scaffold`, `PreferenceCategory`), and Windows (`NavigationView`,
//! `SettingsCard`, `CommandBar`) screens to Astra UI by composing:
//! 1. A swappable [`PlatformStrategy`] (OS metrics, theme, dialog order, keymap).
//! 2. A [`CrossOsSymbolMap`] for icon normalization.
//! 3. An open registry of [`ForeignNodeAdapter`]s for custom legacy widgets.

use super::strategy::{DialogButtonOrder, NavChromeStyle, PlatformStrategy};
use super::symbols::{CrossOsSymbolMap, SymbolResolver};
use crate::ui::{button, container, divider, hstack, switch, text, vstack};
use astra_style_layout::ThemeTokens;
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};
use std::collections::BTreeMap;

/// One row inside a ported system Settings / Preferences screen.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingRow {
    Toggle {
        title: String,
        subtitle: Option<String>,
        icon: Option<String>,
        value: bool,
    },
    Value {
        title: String,
        value: String,
        icon: Option<String>,
    },
    Action {
        title: String,
        button_label: String,
        destructive: bool,
    },
}

/// High-level system-app UI patterns shared across macOS, iOS, Android, and Windows.
#[derive(Debug, Clone, PartialEq)]
pub enum SystemPattern {
    /// Grouped settings/preferences section (`Form`, `PreferenceCategory`, `SettingsCard`).
    SettingsSection {
        title: String,
        rows: Vec<SettingRow>,
    },
    /// Split master-detail shell (`NavigationSplitView`, `NavigationView`, `Scaffold`).
    MasterDetail {
        sidebar_title: String,
        items: Vec<String>,
        selected_index: usize,
        detail_title: String,
        detail_body: String,
    },
    /// System confirmation alert whose button order adapts to `PlatformMetrics::dialog_order`.
    Dialog {
        title: String,
        message: String,
        primary_label: String,
        secondary_label: String,
        destructive: bool,
    },
}

/// Generic declarative AST node representing a widget from a foreign UI toolkit
/// (e.g., XAML `WinUI.InfoBar`, SwiftUI `LabeledContent`, Compose `AssistChip`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignNode {
    pub kind: String,
    pub props: BTreeMap<String, String>,
    pub children: Vec<ForeignNode>,
}

impl ForeignNode {
    #[must_use]
    pub fn new(kind: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            props: BTreeMap::new(),
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_prop(mut self, key: impl Into<String>, val: impl Into<String>) -> Self {
        self.props.insert(key.into(), val.into());
        self
    }

    #[must_use]
    pub fn with_child(mut self, child: ForeignNode) -> Self {
        self.children.push(child);
        self
    }
}

/// Open/Closed adapter translating a foreign toolkit widget (`ForeignNode`) into an Astra [`ViewNode`].
pub trait ForeignNodeAdapter {
    fn adapt(
        &self,
        node: &ForeignNode,
        strategy: &dyn PlatformStrategy,
        symbols: &dyn SymbolResolver,
        theme: &ThemeTokens,
    ) -> ViewNode;
}

/// Composable porting facade combining a [`PlatformStrategy`], [`CrossOsSymbolMap`],
/// and an open registry of [`ForeignNodeAdapter`]s.
pub struct PortingKit {
    strategy: Box<dyn PlatformStrategy>,
    pub symbols: CrossOsSymbolMap,
    adapters: BTreeMap<String, Box<dyn ForeignNodeAdapter>>,
    pub dark_mode: bool,
}

impl PortingKit {
    #[must_use]
    pub fn new(strategy: Box<dyn PlatformStrategy>, dark_mode: bool) -> Self {
        Self {
            strategy,
            symbols: CrossOsSymbolMap::with_standard_os_aliases(),
            adapters: BTreeMap::new(),
            dark_mode,
        }
    }

    /// Swaps the active [`PlatformStrategy`] at runtime (Strategy pattern).
    pub fn set_strategy(&mut self, strategy: Box<dyn PlatformStrategy>) {
        self.strategy = strategy;
    }

    #[must_use]
    pub fn strategy(&self) -> &dyn PlatformStrategy {
        self.strategy.as_ref()
    }

    /// Computes the active OS-appropriate [`ThemeTokens`].
    #[must_use]
    pub fn theme(&self) -> ThemeTokens {
        self.strategy.theme(self.dark_mode)
    }

    /// Registers a custom [`ForeignNodeAdapter`] for `foreign_kind` (OCP extension point).
    pub fn register_adapter(
        &mut self,
        foreign_kind: impl Into<String>,
        adapter: Box<dyn ForeignNodeAdapter>,
    ) {
        self.adapters.insert(foreign_kind.into(), adapter);
    }

    /// Adapts a [`ForeignNode`] using the registered adapter, or falls back to a clean text node.
    #[must_use]
    pub fn adapt_foreign(&self, node: &ForeignNode) -> ViewNode {
        let theme = self.theme();
        if let Some(adapter) = self.adapters.get(&node.kind) {
            return adapter.adapt(node, self.strategy.as_ref(), &self.symbols, &theme);
        }
        let label = node
            .props
            .get("title")
            .or_else(|| node.props.get("text"))
            .cloned()
            .unwrap_or_else(|| node.kind.clone());
        let mut next_id = 1_u64;
        text(label).font_size(self.strategy.metrics().body_font_size).into_node(&mut next_id)
    }

    /// Renders a [`SystemPattern`] adapted to the active [`PlatformStrategy`]'s metrics,
    /// navigation chrome, button ordering, and symbol aliases.
    #[must_use]
    pub fn render_pattern(&self, pattern: &SystemPattern) -> ViewNode {
        let metrics = self.strategy.metrics();
        let theme = self.theme();
        let mut next_id = 1_u64;

        match pattern {
            SystemPattern::SettingsSection { title, rows } => {
                let mut col = vstack(metrics.spacing_unit)
                    .push(text(title.clone()).font_size(metrics.title_font_size));

                let mut card = vstack(metrics.spacing_unit * 0.75);
                for (idx, row) in rows.iter().enumerate() {
                    if idx > 0 {
                        card = card.push(divider());
                    }
                    match row {
                        SettingRow::Toggle {
                            title,
                            subtitle,
                            icon,
                            value,
                        } => {
                            let prefix = icon
                                .as_deref()
                                .map(|s| format!("[{}] ", self.symbols.resolve(s)))
                                .unwrap_or_default();
                            let mut left = vstack(2.0).push(
                                text(format!("{prefix}{title}")).font_size(metrics.body_font_size),
                            );
                            if let Some(sub) = subtitle {
                                left = left.push(text(sub.clone()).font_size(metrics.body_font_size - 2.0));
                            }
                            card = card.push(
                                hstack(metrics.spacing_unit)
                                    .push(left)
                                    .push(switch("", *value)),
                            );
                        }
                        SettingRow::Value { title, value, icon } => {
                            let prefix = icon
                                .as_deref()
                                .map(|s| format!("[{}] ", self.symbols.resolve(s)))
                                .unwrap_or_default();
                            card = card.push(
                                hstack(metrics.spacing_unit)
                                    .push(text(format!("{prefix}{title}")).font_size(metrics.body_font_size))
                                    .push(text(value.clone()).font_size(metrics.body_font_size)),
                            );
                        }
                        SettingRow::Action {
                            title,
                            button_label,
                            destructive,
                        } => {
                            let style = if *destructive {
                                ButtonStyle::Destructive
                            } else {
                                ButtonStyle::Secondary
                            };
                            card = card.push(
                                hstack(metrics.spacing_unit)
                                    .push(text(title.clone()).font_size(metrics.body_font_size))
                                    .push(button(button_label.clone()).style(style)),
                            );
                        }
                    }
                }
                col = col.push(
                    container(card)
                        .background(theme.surface)
                        .rounded(metrics.card_radius)
                        .pad(metrics.spacing_unit),
                );
                col.into_node(&mut next_id)
            }

            SystemPattern::MasterDetail {
                sidebar_title,
                items,
                selected_index,
                detail_title,
                detail_body,
            } => {
                let mut nav_col = vstack(metrics.spacing_unit * 0.5)
                    .push(text(sidebar_title.clone()).font_size(metrics.body_font_size));
                for (i, item) in items.iter().enumerate() {
                    let style = if i == *selected_index {
                        ButtonStyle::Primary
                    } else {
                        ButtonStyle::Ghost
                    };
                    nav_col = nav_col.push(button(item.clone()).style(style));
                }

                let detail = vstack(metrics.spacing_unit)
                    .push(text(detail_title.clone()).font_size(metrics.title_font_size))
                    .push(text(detail_body.clone()).font_size(metrics.body_font_size));

                match metrics.nav_chrome {
                    NavChromeStyle::BottomTabsLargeTitle => vstack(metrics.spacing_unit)
                        .push(detail)
                        .push(divider())
                        .push(nav_col)
                        .into_node(&mut next_id),
                    _ => hstack(metrics.spacing_unit * 1.5)
                        .push(
                            container(nav_col)
                                .background(theme.surface)
                                .rounded(metrics.card_radius)
                                .pad(metrics.spacing_unit),
                        )
                        .push(detail)
                        .into_node(&mut next_id),
                }
            }

            SystemPattern::Dialog {
                title,
                message,
                primary_label,
                secondary_label,
                destructive,
            } => {
                let primary_style = if *destructive {
                    ButtonStyle::Destructive
                } else {
                    ButtonStyle::Primary
                };
                let primary_btn = button(primary_label.clone()).style(primary_style);
                let secondary_btn = button(secondary_label.clone()).style(ButtonStyle::Secondary);

                let actions = match metrics.dialog_order {
                    DialogButtonOrder::PrimaryRight => hstack(metrics.spacing_unit)
                        .push(secondary_btn)
                        .push(primary_btn),
                    DialogButtonOrder::PrimaryLeft => hstack(metrics.spacing_unit)
                        .push(primary_btn)
                        .push(secondary_btn),
                };

                container(
                    vstack(metrics.spacing_unit)
                        .push(text(title.clone()).font_size(metrics.title_font_size))
                        .push(text(message.clone()).font_size(metrics.body_font_size))
                        .push(actions),
                )
                .background(theme.surface)
                .rounded(metrics.card_radius)
                .pad(metrics.spacing_unit * 1.5)
                .into_node(&mut next_id)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::porting::strategy::{AndroidStrategy, MacOsStrategy, WindowsStrategy};

    struct WinUiInfoBarAdapter;

    impl ForeignNodeAdapter for WinUiInfoBarAdapter {
        fn adapt(
            &self,
            node: &ForeignNode,
            strategy: &dyn PlatformStrategy,
            _symbols: &dyn SymbolResolver,
            theme: &ThemeTokens,
        ) -> ViewNode {
            let msg = node.props.get("Message").cloned().unwrap_or_default();
            let mut next_id = 1_u64;
            container(text(format!("[InfoBar] {msg}")).font_size(strategy.metrics().body_font_size))
                .background(theme.surface)
                .rounded(strategy.metrics().control_radius)
                .pad(8.0)
                .into_node(&mut next_id)
        }
    }

    #[test]
    fn porting_kit_switches_dialog_button_order_between_macos_and_windows() {
        let dialog = SystemPattern::Dialog {
            title: "Erase Disk?".into(),
            message: "This action cannot be undone.".into(),
            primary_label: "Erase".into(),
            secondary_label: "Cancel".into(),
            destructive: true,
        };

        let mac_kit = PortingKit::new(Box::new(MacOsStrategy), true);
        let mac_node = mac_kit.render_pattern(&dialog);
        let mac_actions = &mac_node.children[0].children[2].children;
        assert_eq!(mac_actions[0].label.as_deref(), Some("Cancel"));
        assert_eq!(mac_actions[1].label.as_deref(), Some("Erase"));

        let win_kit = PortingKit::new(Box::new(WindowsStrategy), true);
        let win_node = win_kit.render_pattern(&dialog);
        let win_actions = &win_node.children[0].children[2].children;
        assert_eq!(win_actions[0].label.as_deref(), Some("Erase"));
        assert_eq!(win_actions[1].label.as_deref(), Some("Cancel"));
    }

    #[test]
    fn porting_kit_supports_ocp_custom_foreign_adapters_and_strategy_swap() {
        let mut kit = PortingKit::new(Box::new(WindowsStrategy), false);
        kit.register_adapter("WinUI.InfoBar", Box::new(WinUiInfoBarAdapter));

        let foreign = ForeignNode::new("WinUI.InfoBar")
            .with_prop("Message", "Update ready to install");
        let adapted = kit.adapt_foreign(&foreign);
        assert_eq!(
            adapted.children[0].label.as_deref(),
            Some("[InfoBar] Update ready to install")
        );

        // Runtime strategy swap to Android without changing caller code
        kit.set_strategy(Box::new(AndroidStrategy));
        assert_eq!(kit.strategy().metrics().min_hit_target, 48.0);
        let settings = SystemPattern::SettingsSection {
            title: "Network".into(),
            rows: vec![SettingRow::Toggle {
                title: "Wi-Fi".into(),
                subtitle: Some("Connected".into()),
                icon: Some("wifi".into()),
                value: true,
            }],
        };
        let rendered = kit.render_pattern(&settings);
        assert_eq!(rendered.children.len(), 2);
    }
}
