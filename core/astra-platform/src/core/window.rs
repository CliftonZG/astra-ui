//! Platform window abstraction, safe-area insets, multi-window/multi-monitor registry, and lifecycle events.

use crate::responsive::PlatformKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Unique identifier for a native or embedded window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct WindowId(pub u64);

/// Unique identifier for a physical or virtual display/monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DisplayId(pub u64);

/// Metadata describing an attached monitor or mobile display.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub id: DisplayId,
    pub name: String,
    pub width_px: u32,
    pub height_px: u32,
    pub scale_factor: f32,
    pub refresh_hz: f32,
    pub is_primary: bool,
}

/// Safe-area insets (notches, home indicator, status bars) designed for mobile from day one.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct SafeAreaInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl SafeAreaInsets {
    /// Creates explicit safe-area insets in logical points.
    #[must_use]
    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    /// Sensible fallback safe-area insets before native window insets are delivered.
    #[must_use]
    pub const fn default_for(platform: PlatformKind) -> Self {
        match platform {
            PlatformKind::Android => Self::new(42.0, 0.0, 24.0, 0.0),
            PlatformKind::Ios => Self::new(48.0, 0.0, 34.0, 0.0),
            PlatformKind::MacOs
            | PlatformKind::Windows
            | PlatformKind::Linux
            | PlatformKind::Web => Self::new(0.0, 0.0, 0.0, 0.0),
        }
    }

    /// Returns `true` when all four insets are zero.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.top == 0.0 && self.right == 0.0 && self.bottom == 0.0 && self.left == 0.0
    }
}

/// Logical/physical surface dimensions and scale factor.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SurfaceMetrics {
    pub width: f32,
    pub height: f32,
    pub scale_factor: f32,
    pub safe_area: SafeAreaInsets,
}

/// Declarative window creation configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowConfig {
    pub title: String,
    pub width: f32,
    pub height: f32,
    pub resizable: bool,
    pub transparent: bool,
}

/// Tracked state of a live window in a multi-window / multi-monitor session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowRecord {
    pub id: WindowId,
    pub title: String,
    pub display_id: DisplayId,
    pub metrics: SurfaceMetrics,
    pub focused: bool,
    #[serde(default)]
    pub minimized: bool,
    #[serde(default)]
    pub occluded: bool,
}

impl WindowRecord {
    /// Returns `true` when this window should actively tick animations and submit GPU frames.
    #[must_use]
    pub fn is_rendering_active(&self) -> bool {
        !self.minimized && !self.occluded && self.metrics.width > 0.0 && self.metrics.height > 0.0
    }
}

/// Registry coordinating multiple windows across one or more physical displays.
#[derive(Debug, Default)]
pub struct MultiWindowRegistry {
    displays: BTreeMap<DisplayId, DisplayInfo>,
    windows: BTreeMap<WindowId, WindowRecord>,
}

impl MultiWindowRegistry {
    /// Creates an empty multi-window / multi-monitor registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers or updates an attached display.
    pub fn register_display(&mut self, info: DisplayInfo) {
        self.displays.insert(info.id, info);
    }

    /// Lists all known displays in deterministic ID order.
    pub fn displays(&self) -> impl Iterator<Item = &DisplayInfo> {
        self.displays.values()
    }

    /// Registers or replaces a window record.
    pub fn register_window(&mut self, record: WindowRecord) {
        if record.focused {
            for win in self.windows.values_mut() {
                win.focused = false;
            }
        }
        self.windows.insert(record.id, record);
    }

    /// Removes a closed window and returns its last record if present.
    pub fn remove_window(&mut self, id: WindowId) -> Option<WindowRecord> {
        self.windows.remove(&id)
    }

    /// Marks `id` as the sole focused window. Returns `true` if the window exists.
    pub fn set_focused(&mut self, id: WindowId) -> bool {
        if !self.windows.contains_key(&id) {
            return false;
        }
        for (wid, win) in &mut self.windows {
            win.focused = *wid == id;
        }
        true
    }

    /// Reassigns `id` to `display_id`. Returns `true` if both window and display exist.
    pub fn move_window_to_display(&mut self, id: WindowId, display_id: DisplayId) -> bool {
        if !self.displays.contains_key(&display_id) {
            return false;
        }
        if let Some(win) = self.windows.get_mut(&id) {
            win.display_id = display_id;
            return true;
        }
        false
    }

    /// Returns the currently focused window, if any.
    #[must_use]
    pub fn active_window(&self) -> Option<&WindowRecord> {
        self.windows.values().find(|w| w.focused)
    }

    /// Lists all windows currently assigned to `display_id`.
    pub fn windows_on_display(&self, display_id: DisplayId) -> Vec<&WindowRecord> {
        self.windows
            .values()
            .filter(|w| w.display_id == display_id)
            .collect()
    }

    /// Updates the minimized state for `id`. Returns `true` if the window exists.
    pub fn set_minimized(&mut self, id: WindowId, minimized: bool) -> bool {
        if let Some(win) = self.windows.get_mut(&id) {
            win.minimized = minimized;
            return true;
        }
        false
    }

    /// Updates the occluded state for `id`. Returns `true` if the window exists.
    pub fn set_occluded(&mut self, id: WindowId, occluded: bool) -> bool {
        if let Some(win) = self.windows.get_mut(&id) {
            win.occluded = occluded;
            return true;
        }
        false
    }

    /// Returns `true` when `id` exists and is not minimized, occluded, or zero-sized.
    #[must_use]
    pub fn is_window_active(&self, id: WindowId) -> bool {
        self.windows
            .get(&id)
            .is_some_and(WindowRecord::is_rendering_active)
    }

    /// Returns `true` if at least one registered window is actively visible and non-zero-sized.
    #[must_use]
    pub fn has_any_active_window(&self) -> bool {
        self.windows.values().any(WindowRecord::is_rendering_active)
    }
}

/// Native window lifecycle events delivered to the framework event loop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum WindowEvent {
    Resized(SurfaceMetrics),
    FocusChanged(bool),
    CloseRequested,
    ThemeChanged { dark: bool },
    RedrawRequested,
}

/// Platform-agnostic native window contract.
pub trait PlatformWindow {
    fn id(&self) -> WindowId;
    fn metrics(&self) -> SurfaceMetrics;
    fn set_title(&mut self, title: &str);
    fn request_redraw(&mut self);
}
