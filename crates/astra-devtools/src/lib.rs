//! Live frame, invalidation, layout, paint, and GPU memory profiler for Astra UI.
//!
//! # Example
//!
//! ```rust
//! use astra_devtools::{DevToolsInspector, InvalidationReason};
//!
//! let mut inspector = DevToolsInspector::new();
//! inspector.record_invalidation(42, InvalidationReason::SignalChanged("count".into()));
//! inspector.record_frame(1, 3, 2, 1, 4, 4096);
//! assert_eq!(inspector.frames_recorded(), 1);
//! ```

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod inspection;
pub use inspection::{inspector, overlays, profiler};
pub mod automation;
pub mod inspector_ui;
pub mod server;
pub mod snapshot;
pub use automation::{
    dispatch_automation_json, AutomationCommand, AutomationHandler, AutomationNode,
    AutomationResponse,
};
pub use server::DevtoolsServer;
pub use snapshot::{
    audit_elements, diff_snapshots, format_diff_text, format_snapshot_text, AuditIssue,
    AuditSeverity, SnapshotChange, SnapshotDiff, SnapshotElement, TraceEntry,
};
#[cfg(feature = "hot-reload")]
mod live_file;
#[cfg(feature = "hot-reload")]
pub use live_file::LiveFile;
#[cfg(feature = "hot-reload")]
mod hot_reload;
#[cfg(feature = "hot-reload")]
pub use hot_reload::{
    CodePatchPort, HotReload, HybridReloadCoordinator, HybridReloadResult, JumpSlot, JumpTable,
    PatchOutcome, ReloadIssue, ReloadLocation, ReloadRejection, ReloadReport, ReloadSurface,
    ReloadUpdate, RenderScope, SurfaceId,
};
mod live_values;
#[cfg(feature = "hot-reload")]
#[doc(hidden)]
pub use live_values::source::instrument_component;
pub use live_values::LiveValues;

pub use inspector::{InspectedNode, InspectorRect, InspectorSnapshot};
pub use inspector_ui::{
    apply_hex_color, parse_key_value_patch, BoxModelSnapshot, DevToolsInspectorState,
    InspectorNode, LiveTokenPatch,
};
pub use overlays::{DebugOverlays, OverlayKind};
pub use profiler::{FrameBudget, FrameSample, RefreshTarget};

/// Reason a widget or render node was invalidated during a frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InvalidationReason {
    SignalChanged(String),
    StyleChanged,
    LayoutConstraintsChanged,
    ExplicitPaintDirty,
}

/// Per-widget profiling counters exposed to the live UI inspector.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WidgetMetrics {
    pub widget_id: u64,
    pub update_count: u64,
    pub last_reason: Option<InvalidationReason>,
    pub caused_layout: bool,
    pub cached_paint: bool,
}

/// Breakdown of work performed in a single incremental frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameProfile {
    pub frame_index: u64,
    pub styles_recalculated: usize,
    pub layouts_recomputed: usize,
    pub nodes_repainted: usize,
    pub nodes_reused: usize,
    pub gpu_bytes: usize,
}

/// Lightweight live inspector collecting frame breakdowns and widget invalidation reasons.
#[derive(Debug, Default)]
pub struct DevToolsInspector {
    widgets: BTreeMap<u64, WidgetMetrics>,
    frames: Vec<FrameProfile>,
}

impl DevToolsInspector {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_invalidation(&mut self, widget_id: u64, reason: InvalidationReason) {
        let entry = self
            .widgets
            .entry(widget_id)
            .or_insert_with(|| WidgetMetrics {
                widget_id,
                ..WidgetMetrics::default()
            });
        entry.update_count += 1;
        entry.caused_layout = matches!(reason, InvalidationReason::LayoutConstraintsChanged);
        entry.last_reason = Some(reason);
    }

    pub fn record_frame(
        &mut self,
        frame_index: u64,
        styles_recalculated: usize,
        layouts_recomputed: usize,
        nodes_repainted: usize,
        nodes_reused: usize,
        gpu_bytes: usize,
    ) {
        self.frames.push(FrameProfile {
            frame_index,
            styles_recalculated,
            layouts_recomputed,
            nodes_repainted,
            nodes_reused,
            gpu_bytes,
        });
    }

    #[must_use]
    pub fn widget_metrics(&self, widget_id: u64) -> Option<&WidgetMetrics> {
        self.widgets.get(&widget_id)
    }

    #[must_use]
    pub fn last_frame(&self) -> Option<&FrameProfile> {
        self.frames.last()
    }

    #[must_use]
    pub fn frames_recorded(&self) -> usize {
        self.frames.len()
    }
}
