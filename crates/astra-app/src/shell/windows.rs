//! Named multi-window registry for `astra-app`, inspired by Tauri's `WebviewWindow` manager.
//!
//! Tracks logical window labels (`"main"`, `"settings"`, `"inspector"`) so capabilities,
//! plugins, and cross-window routing can address windows by stable name instead of raw OS IDs.

use crate::AppConfig;
use std::collections::BTreeMap;

/// Logical state tracked for each registered window.
#[derive(Debug, Clone)]
pub struct WindowEntry {
    pub label: String,
    pub config: AppConfig,
    pub visible: bool,
    pub focused: bool,
}

/// Manages named application windows with unique labels.
#[derive(Debug, Default)]
pub struct WindowManager {
    windows: BTreeMap<String, WindowEntry>,
}

impl WindowManager {
    /// Creates an empty window manager.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new window under `label`. Returns `false` if `label` is already taken.
    pub fn register(&mut self, label: impl Into<String>, config: AppConfig) -> bool {
        let label = label.into();
        if self.windows.contains_key(&label) {
            return false;
        }
        self.windows.insert(
            label.clone(),
            WindowEntry {
                label,
                config,
                visible: true,
                focused: false,
            },
        );
        true
    }

    /// Removes and returns the window entry for `label`.
    pub fn close(&mut self, label: &str) -> Option<WindowEntry> {
        self.windows.remove(label)
    }

    /// Returns the window entry for `label`, if registered.
    #[must_use]
    pub fn get(&self, label: &str) -> Option<&WindowEntry> {
        self.windows.get(label)
    }

    /// Updates focus to `label` (clearing focus on all other windows).
    pub fn set_focused(&mut self, label: &str) -> bool {
        if !self.windows.contains_key(label) {
            return false;
        }
        for (k, entry) in &mut self.windows {
            entry.focused = k == label;
        }
        true
    }

    /// Updates visibility for `label`.
    pub fn set_visible(&mut self, label: &str, visible: bool) -> bool {
        let Some(entry) = self.windows.get_mut(label) else {
            return false;
        };
        entry.visible = visible;
        true
    }

    /// Returns the label of the currently focused window, if any.
    #[must_use]
    pub fn focused_label(&self) -> Option<&str> {
        self.windows
            .values()
            .find(|w| w.focused)
            .map(|w| w.label.as_str())
    }

    /// Returns the number of registered windows.
    #[must_use]
    pub fn len(&self) -> usize {
        self.windows.len()
    }

    /// Returns `true` if no windows are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_manager_tracks_unique_labels_focus_and_visibility() {
        let mut mgr = WindowManager::new();
        assert!(mgr.register("main", AppConfig::default().title("Main")));
        assert!(!mgr.register("main", AppConfig::default().title("Duplicate")));
        assert!(mgr.register("settings", AppConfig::default().title("Settings")));
        assert_eq!(mgr.len(), 2);

        assert!(mgr.set_focused("main"));
        assert_eq!(mgr.focused_label(), Some("main"));
        assert!(mgr.set_focused("settings"));
        assert_eq!(mgr.focused_label(), Some("settings"));
        assert!(!mgr.get("main").unwrap().focused);

        assert!(mgr.set_visible("settings", false));
        assert!(!mgr.get("settings").unwrap().visible);

        assert!(mgr.close("settings").is_some());
        assert_eq!(mgr.len(), 1);
        assert_eq!(mgr.focused_label(), None);
    }
}
