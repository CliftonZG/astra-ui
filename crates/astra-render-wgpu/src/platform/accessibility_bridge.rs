//! Retained native accessibility bridge implementing [`astra_platform::AccessibilityBridgePort`].

use astra_platform::{AccessibilityAnnouncement, AccessibilityBridgePort, SemanticsTree};
use std::collections::VecDeque;

const DEFAULT_MAX_ANNOUNCEMENTS: usize = 64;

/// Stateful accessibility bridge retaining the latest semantics snapshot, diff IDs, focus,
/// and a bounded FIFO queue of live-region announcements.
#[derive(Debug, Clone)]
pub struct NativeAccessibilityBridge {
    snapshot: SemanticsTree,
    last_changed_ids: Vec<u64>,
    last_focus: Option<u64>,
    announcements: VecDeque<AccessibilityAnnouncement>,
    max_announcements: usize,
}

impl Default for NativeAccessibilityBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeAccessibilityBridge {
    /// Creates a new bridge with the default bounded announcement capacity (64).
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_MAX_ANNOUNCEMENTS)
    }

    /// Creates a new bridge retaining at most `max_announcements` queued announcements.
    #[must_use]
    pub fn with_capacity(max_announcements: usize) -> Self {
        Self {
            snapshot: SemanticsTree::new(),
            last_changed_ids: Vec::new(),
            last_focus: None,
            announcements: VecDeque::new(),
            max_announcements: max_announcements.max(1),
        }
    }

    /// Drains all buffered announcements in FIFO order.
    pub fn drain_announcements(&mut self) -> Vec<AccessibilityAnnouncement> {
        self.announcements.drain(..).collect()
    }

    /// Returns the latest synchronized [`SemanticsTree`] snapshot.
    #[must_use]
    pub fn snapshot(&self) -> &SemanticsTree {
        &self.snapshot
    }

    /// Returns the sorted node IDs added or modified during the most recent `sync_tree` call.
    #[must_use]
    pub fn last_changed_ids(&self) -> &[u64] {
        &self.last_changed_ids
    }

    /// Returns the most recently focused semantics node ID, if any.
    #[must_use]
    pub fn last_focus(&self) -> Option<u64> {
        self.last_focus
    }
}

impl AccessibilityBridgePort for NativeAccessibilityBridge {
    fn sync_tree(&mut self, tree: &SemanticsTree) {
        self.last_changed_ids = tree.diff_ids(&self.snapshot);
        self.snapshot = tree.clone();
    }

    fn announce(&mut self, announcement: &AccessibilityAnnouncement) {
        #[cfg(target_os = "ios")]
        crate::platform::ios::accessibility::post_ios_announcement(&announcement.message);
        if self.announcements.len() >= self.max_announcements {
            self.announcements.pop_front();
        }
        self.announcements.push_back(announcement.clone());
    }

    fn set_focus(&mut self, node_id: Option<u64>) {
        self.last_focus = node_id;
    }
}
