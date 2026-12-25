//! Cross-platform Windows & Web [`PlatformAdapter`] strategy implementations (OCP).
//!
//! Provides honest, zero-dependency adapters that compile and unit-test on every host OS.
//! Live OS hooks (`#[cfg(target_os = "windows")]` UIA/ClearType/Direct3D11 and
//! `#[cfg(target_arch = "wasm32")]` WebGPU/ARIA) attach cleanly behind these structs.

use crate::accessibility::SemanticsTree;
use crate::core::platform::{PlatformAdapter, PlatformCapabilities, PlatformTarget};
use serde::{Deserialize, Serialize};

/// Windows accessibility & typography metrics mirrored from OS APIs (`SystemParametersInfoW`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowsSystemMetrics {
    pub clear_type_enabled: bool,
    pub high_contrast: bool,
    pub reduced_motion: bool,
    pub text_scale_factor: f32,
    pub caret_blink_ms: u32,
    pub caret_width_px: u32,
}

impl Default for WindowsSystemMetrics {
    fn default() -> Self {
        Self {
            clear_type_enabled: true,
            high_contrast: false,
            reduced_motion: false,
            text_scale_factor: 1.0,
            caret_blink_ms: 530,
            caret_width_px: 1,
        }
    }
}

/// Strategy adapter targeting Windows (D3D11 / UI Automation / Direct Manipulation hooks).
#[derive(Debug, Default)]
pub struct WindowsAdapter {
    pub metrics: WindowsSystemMetrics,
    pub last_synced_nodes: usize,
    pub sync_count: u64,
}

impl WindowsAdapter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl PlatformAdapter for WindowsAdapter {
    fn target(&self) -> PlatformTarget {
        PlatformTarget::Windows
    }

    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            native_menus: true,
            native_file_dialogs: true,
            multi_window: true,
            touch_primary: false,
            webgpu: false,
        }
    }

    fn sync_accessibility(&mut self, tree: &SemanticsTree) {
        self.last_synced_nodes = tree.len();
        self.sync_count = self.sync_count.saturating_add(1);
    }
}

/// Strategy adapter targeting Web/WASM (WebGPU + ARIA mirror hooks).
#[derive(Debug, Default)]
pub struct WebAdapter {
    pub webgpu_available: bool,
    pub last_synced_nodes: usize,
    pub sync_count: u64,
}

impl WebAdapter {
    #[must_use]
    pub fn new(webgpu_available: bool) -> Self {
        Self {
            webgpu_available,
            last_synced_nodes: 0,
            sync_count: 0,
        }
    }
}

impl PlatformAdapter for WebAdapter {
    fn target(&self) -> PlatformTarget {
        PlatformTarget::Web
    }

    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            native_menus: false,
            native_file_dialogs: false,
            multi_window: false,
            touch_primary: false,
            webgpu: self.webgpu_available,
        }
    }

    fn sync_accessibility(&mut self, tree: &SemanticsTree) {
        self.last_synced_nodes = tree.len();
        self.sync_count = self.sync_count.saturating_add(1);
    }
}

/// Incremental accessibility tree diff ready to feed `accesskit_winit::Adapter::update_if_active`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct A11yTreeDiff {
    pub added_or_updated: Vec<u64>,
    pub removed: Vec<u64>,
}

/// Stateful bridge translating Astra [`SemanticsTree`] updates into incremental diffs
/// suitable for `AccessKit` (VoiceOver / UIA / AT-SPI) without pulling mandatory OS crates.
#[derive(Debug, Default)]
pub struct AccessKitBridgeAdapter {
    last_ids: std::collections::BTreeSet<u64>,
    last_snapshot: std::collections::BTreeMap<u64, String>,
    pub update_count: u64,
}

impl AccessKitBridgeAdapter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Computes added/updated/removed node IDs since the previous sync.
    pub fn diff_and_sync(&mut self, tree: &SemanticsTree) -> A11yTreeDiff {
        let mut current_ids = std::collections::BTreeSet::new();
        let mut added_or_updated = Vec::new();
        for (id, node) in tree.iter() {
            current_ids.insert(*id);
            let fingerprint = format!("{:?}|{}|{:?}", node.role, node.label, node.state);
            let changed = self
                .last_snapshot
                .get(id)
                .is_none_or(|prev| prev != &fingerprint);
            if changed {
                added_or_updated.push(*id);
                self.last_snapshot.insert(*id, fingerprint);
            }
        }
        let removed: Vec<u64> = self.last_ids.difference(&current_ids).copied().collect();
        for id in &removed {
            self.last_snapshot.remove(id);
        }
        self.last_ids = current_ids;
        self.update_count = self.update_count.saturating_add(1);
        A11yTreeDiff {
            added_or_updated,
            removed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::{SemanticsNode, SemanticsRole, SemanticsState};

    #[test]
    fn windows_and_web_adapters_implement_platform_adapter() {
        let mut tree = SemanticsTree::new();
        tree.upsert(SemanticsNode {
            id: 1,
            role: SemanticsRole::Button,
            label: "Save".into(),
            state: SemanticsState::default(),
            children: vec![],
            bounds: None,
        });

        let mut win = WindowsAdapter::new();
        assert_eq!(win.target(), PlatformTarget::Windows);
        assert!(win.capabilities().multi_window);
        assert!(win.metrics.clear_type_enabled);
        win.sync_accessibility(&tree);
        assert_eq!(win.last_synced_nodes, 1);
        assert_eq!(win.sync_count, 1);

        let mut web = WebAdapter::new(true);
        assert_eq!(web.target(), PlatformTarget::Web);
        assert!(web.capabilities().webgpu);
        assert!(!web.capabilities().multi_window);
        web.sync_accessibility(&tree);
        assert_eq!(web.last_synced_nodes, 1);
        assert_eq!(web.sync_count, 1);
    }

    #[test]
    fn accesskit_bridge_emits_incremental_added_updated_and_removed_diffs() {
        let mut bridge = AccessKitBridgeAdapter::new();
        let mut tree = SemanticsTree::new();
        tree.upsert(SemanticsNode {
            id: 1,
            role: SemanticsRole::Button,
            label: "Run".into(),
            state: SemanticsState::default(),
            children: vec![],
            bounds: None,
        });
        let d1 = bridge.diff_and_sync(&tree);
        assert_eq!(d1.added_or_updated, vec![1]);
        assert!(d1.removed.is_empty());

        // Unchanged sync emits empty diff.
        let d2 = bridge.diff_and_sync(&tree);
        assert!(d2.added_or_updated.is_empty());
        assert!(d2.removed.is_empty());

        // Label change marks updated; removal reports removed.
        tree.upsert(SemanticsNode {
            id: 1,
            role: SemanticsRole::Button,
            label: "Stop".into(),
            state: SemanticsState::default(),
            children: vec![],
            bounds: None,
        });
        let d3 = bridge.diff_and_sync(&tree);
        assert_eq!(d3.added_or_updated, vec![1]);

        tree.remove(1);
        let d4 = bridge.diff_and_sync(&tree);
        assert!(d4.added_or_updated.is_empty());
        assert_eq!(d4.removed, vec![1]);
    }
}
