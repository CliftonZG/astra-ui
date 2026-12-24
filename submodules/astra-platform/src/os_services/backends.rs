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
}
