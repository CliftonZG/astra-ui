//! Compositing layer identifiers, coalescing damage regions, and incremental `FramePlan`.

use crate::display_list::Rect;
use serde::{Deserialize, Serialize};

/// Compositing layer bucket separating rarely-changing content from high-frequency overlays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
pub struct LayerId(pub u64);

impl LayerId {
    /// Primary cached backdrop layer (toolbar, sidebar, editor text, AI pane, status bar).
    pub const BACKDROP: Self = Self(0);
    /// Lightweight high-frequency overlay layer (blinking caret, drag preview, hover highlight).
    pub const OVERLAY: Self = Self(1);
}

/// Coalescing list of dirty screen-space rectangles accumulated during a frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DamageRegion {
    rects: Vec<Rect>,
    max_rects: usize,
}

impl DamageRegion {
    const DEFAULT_MAX_RECTS: usize = 16;

    #[must_use]
    pub fn new() -> Self {
        Self {
            rects: Vec::new(),
            max_rects: Self::DEFAULT_MAX_RECTS,
        }
    }

    /// Adds a non-empty dirty rectangle, merging with any overlapping existing entry.
    pub fn add(&mut self, rect: Rect) {
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return;
        }
        let mut merged = rect;
        let mut i = 0;
        while i < self.rects.len() {
            if self.rects[i].intersects(merged) {
                merged = merged.union(self.rects.swap_remove(i));
            } else {
                i += 1;
            }
        }
        self.rects.push(merged);
        if self.rects.len() > self.max_rects {
            let union = self
                .rects
                .drain(..)
                .reduce(Rect::union)
                .unwrap_or_default();
            self.rects.push(union);
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    #[must_use]
    pub fn rects(&self) -> &[Rect] {
        &self.rects
    }

    #[must_use]
    pub fn union_bounds(&self) -> Option<Rect> {
        self.rects.iter().copied().reduce(Rect::union)
    }

    /// Total dirty area in square logical pixels (sum of coalesced rects).
    #[must_use]
    pub fn total_area(&self) -> f32 {
        self.rects.iter().map(|r| r.width * r.height).sum()
    }

    pub fn clear(&mut self) {
        self.rects.clear();
    }
}

/// GPU submission plan emitted by [`crate::RenderTree::plan_and_rebuild`].
#[derive(Debug, Clone, PartialEq)]
pub enum FramePlan {
    /// Zero dirty nodes — caller should skip swapchain acquisition and present completely.
    NoOp,
    /// Only [`LayerId::OVERLAY`] changed; cached backdrop texture remains 100% valid.
    OverlayPartial {
        damage_rects: Vec<Rect>,
        damage_ratio: f32,
    },
    /// [`LayerId::BACKDROP`] changed (or damage exceeded threshold); rebuild backdrop texture.
    FullBackdrop { damage_rects: Vec<Rect> },
}
