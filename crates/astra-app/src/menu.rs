//! Declarative menu bar and system tray model for `astra-app`, inspired by Tauri's `menu`/`tray`.
//!
//! Platform-agnostic representation that backends can map directly to macOS `NSMenu`,
//! Windows `HMENU`, or Linux `DBusMenu` / status notifier items.

/// A single entry inside a menu or submenu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    /// Clickable action item with stable `id`, display `label`, optional shortcut, and enabled state.
    Action {
        id: String,
        label: String,
        accelerator: Option<String>,
        enabled: bool,
    },
    /// Checkable toggle item with stable `id`, display `label`, and checked state.
    Check {
        id: String,
        label: String,
        checked: bool,
        enabled: bool,
    },
    /// Visual divider line between menu groups.
    Separator,
    /// Nested submenu containing child items.
    Submenu {
        label: String,
        items: Vec<MenuItem>,
    },
}

impl MenuItem {
    /// Creates an enabled action item without an accelerator.
    #[must_use]
    pub fn action(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self::Action {
            id: id.into(),
            label: label.into(),
            accelerator: None,
            enabled: true,
        }
    }

    /// Creates an enabled action item with a keyboard accelerator (e.g. `"CmdOrCtrl+S"`).
    #[must_use]
    pub fn action_with_key(
        id: impl Into<String>,
        label: impl Into<String>,
        accelerator: impl Into<String>,
    ) -> Self {
        Self::Action {
            id: id.into(),
            label: label.into(),
            accelerator: Some(accelerator.into()),
            enabled: true,
        }
    }

    /// Creates an enabled checkable menu item.
    #[must_use]
    pub fn check(id: impl Into<String>, label: impl Into<String>, checked: bool) -> Self {
        Self::Check {
            id: id.into(),
            label: label.into(),
            checked,
            enabled: true,
        }
    }

    /// Creates a nested submenu.
    #[must_use]
    pub fn submenu(label: impl Into<String>, items: Vec<MenuItem>) -> Self {
        Self::Submenu {
            label: label.into(),
            items,
        }
    }

    /// Looks up a checkable item anywhere inside this subtree and toggles its state.
    ///
    /// Returns the new checked state if found.
    pub fn toggle_check(&mut self, target_id: &str) -> Option<bool> {
        match self {
            Self::Check { id, checked, .. } if id == target_id => {
                *checked = !*checked;
                Some(*checked)
            }
            Self::Submenu { items, .. } => {
                for item in items {
                    if let Some(state) = item.toggle_check(target_id) {
                        return Some(state);
                    }
                }
                None
            }
            _ => None,
        }
    }
}

/// System tray icon and context-menu specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayConfig {
    pub id: String,
    pub tooltip: Option<String>,
    pub menu: Vec<MenuItem>,
}

impl TrayConfig {
    /// Creates a tray configuration with an empty context menu.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            tooltip: None,
            menu: Vec::new(),
        }
    }

    #[must_use]
    pub fn tooltip(mut self, tooltip: impl Into<String>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    #[must_use]
    pub fn menu(mut self, items: Vec<MenuItem>) -> Self {
        self.menu = items;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_toggle_check_finds_nested_item_and_builds_tray_config() {
        let mut root = MenuItem::submenu(
            "View",
            vec![
                MenuItem::action_with_key("reload", "Reload", "CmdOrCtrl+R"),
                MenuItem::Separator,
                MenuItem::check("sidebar", "Show Sidebar", true),
            ],
        );

        assert_eq!(root.toggle_check("sidebar"), Some(false));
        assert_eq!(root.toggle_check("sidebar"), Some(true));
        assert_eq!(root.toggle_check("missing"), None);

        let tray = TrayConfig::new("main-tray")
            .tooltip("Astra App")
            .menu(vec![root, MenuItem::action("quit", "Quit")]);
        assert_eq!(tray.id, "main-tray");
        assert_eq!(tray.tooltip.as_deref(), Some("Astra App"));
        assert_eq!(tray.menu.len(), 2);
    }
}
