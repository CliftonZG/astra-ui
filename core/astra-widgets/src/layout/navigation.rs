//! Navigation stack, tab bars, sidebars, dialogs, menus, and tooltips.

use serde::{Deserialize, Serialize};

/// Named route entry pushed onto a [`NavigationStack`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavRoute {
    pub path: String,
    pub title: String,
}

/// Deterministic back/forward navigation stack.
#[derive(Debug, Clone, Default)]
pub struct NavigationStack {
    entries: Vec<NavRoute>,
}

impl NavigationStack {
    #[must_use]
    pub fn new(root: NavRoute) -> Self {
        Self {
            entries: vec![root],
        }
    }

    pub fn push(&mut self, route: NavRoute) {
        self.entries.push(route);
    }

    pub fn pop(&mut self) -> Option<NavRoute> {
        if self.entries.len() > 1 {
            self.entries.pop()
        } else {
            None
        }
    }

    #[must_use]
    pub fn current(&self) -> Option<&NavRoute> {
        self.entries.last()
    }

    #[must_use]
    pub fn depth(&self) -> usize {
        self.entries.len()
    }
}

/// Tab bar descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabBar {
    pub tabs: Vec<String>,
    pub active_index: usize,
}

/// Modal dialog descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dialog {
    pub title: String,
    pub open: bool,
}
