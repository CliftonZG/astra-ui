//! Target platform identification, capability flags, and `PlatformAdapter` trait.

use crate::accessibility::SemanticsTree;
use serde::{Deserialize, Serialize};

/// Supported multiplatform targets (desktop-first priority).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlatformTarget {
    Windows,
    MacOS,
    Linux,
    Android,
    Ios,
    Web,
    Embedded,
}

/// Runtime capability matrix exposed by a concrete platform adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformCapabilities {
    pub native_menus: bool,
    pub native_file_dialogs: bool,
    pub multi_window: bool,
    pub touch_primary: bool,
    pub webgpu: bool,
}

/// OCP trait implemented by each native OS/browser adapter.
pub trait PlatformAdapter {
    fn target(&self) -> PlatformTarget;
    fn capabilities(&self) -> PlatformCapabilities;
    fn sync_accessibility(&mut self, tree: &SemanticsTree);
}
