//! Responsive [`MediaQuery`] evaluation and CSS-inspired [`GridTemplate`] geometry.

use crate::layout::LayoutRect;
use serde::{Deserialize, Serialize};

/// Snapshot of viewport and user-preference state evaluated by [`MediaQuery`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewportEnv {
    pub width: f32,
    pub height: f32,
    pub dark_mode: bool,
    pub reduced_motion: bool,
    pub scale_factor: f32,
}

impl Default for ViewportEnv {
    fn default() -> Self {
        Self {
            width: 1280.0,
            height: 720.0,
            dark_mode: true,
            reduced_motion: false,
            scale_factor: 1.0,
        }
    }
}

/// Declarative predicate matching viewport size and OS accessibility preferences.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct MediaQuery {
    pub min_width: Option<f32>,
    pub max_width: Option<f32>,
    pub dark_mode: Option<bool>,
    pub reduced_motion: Option<bool>,
}

impl MediaQuery {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn min_width(mut self, w: f32) -> Self {
        self.min_width = Some(w);
        self
    }

    #[must_use]
    pub fn max_width(mut self, w: f32) -> Self {
        self.max_width = Some(w);
        self
    }

    #[must_use]
    pub fn dark_mode(mut self, dark: bool) -> Self {
        self.dark_mode = Some(dark);
        self
    }

    #[must_use]
    pub fn reduced_motion(mut self, reduced: bool) -> Self {
        self.reduced_motion = Some(reduced);
        self
    }

    /// Returns `true` when every configured constraint matches `env`.
    #[must_use]
    pub fn matches(&self, env: &ViewportEnv) -> bool {
        if let Some(min_w) = self.min_width {
            if env.width < min_w {
                return false;
            }
        }
        if let Some(max_w) = self.max_width {
            if env.width > max_w {
                return false;
            }
        }
        if let Some(dark) = self.dark_mode {
            if env.dark_mode != dark {
                return false;
            }
        }
        if let Some(reduced) = self.reduced_motion {
            if env.reduced_motion != reduced {
                return false;
            }
        }
        true
    }
}

/// Declarative multi-column grid specification inspired by CSS `repeat(auto-fit, minmax(...))`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GridTemplate {
    pub columns: u32,
    pub col_gap: f32,
    pub row_gap: f32,
    pub aspect_ratio: Option<f32>,
    pub row_height: f32,
}

impl GridTemplate {
    /// Computes the highest column count that fits inside `available_width` with `min_col_width`.
    #[must_use]
    pub fn auto_fit(
        available_width: f32,
        min_col_width: f32,
        col_gap: f32,
        row_gap: f32,
        row_height: f32,
    ) -> Self {
        let min_w = min_col_width.max(1.0);
        let gap = col_gap.max(0.0);
        let avail = available_width.max(0.0);
        let cols = ((avail + gap) / (min_w + gap)).floor().max(1.0) as u32;
        Self {
            columns: cols,
            col_gap: gap,
            row_gap: row_gap.max(0.0),
            aspect_ratio: None,
            row_height: row_height.max(1.0),
        }
    }

    /// Sets an optional `width / height` ratio overriding fixed `row_height`.
    #[must_use]
    pub fn with_aspect_ratio(mut self, ratio: f32) -> Self {
        self.aspect_ratio = Some(ratio.max(0.05));
        self
    }

    /// Computes the width of each column inside a container of `container_width`.
    #[must_use]
    pub fn column_width(&self, container_width: f32) -> f32 {
        let cols = self.columns.max(1) as f32;
        let total_gap = self.col_gap * (cols - 1.0);
        ((container_width - total_gap) / cols).max(0.0)
    }

    /// Computes the height of each row inside a container of `container_width`.
    #[must_use]
    pub fn resolved_row_height(&self, container_width: f32) -> f32 {
        match self.aspect_ratio {
            Some(ratio) => (self.column_width(container_width) / ratio.max(0.05)).max(1.0),
            None => self.row_height.max(1.0),
        }
    }

    /// Computes the positioned rectangle of item `index` within `container`.
    #[must_use]
    pub fn cell_rect(&self, container: LayoutRect, index: usize) -> LayoutRect {
        let cols = self.columns.max(1) as usize;
        let col = index % cols;
        let row = index / cols;
        let cell_w = self.column_width(container.width);
        let cell_h = self.resolved_row_height(container.width);
        LayoutRect {
            x: container.x + col as f32 * (cell_w + self.col_gap),
            y: container.y + row as f32 * (cell_h + self.row_gap),
            width: cell_w,
            height: cell_h,
        }
    }

    /// Computes total height required to lay out `item_count` items in `container_width`.
    #[must_use]
    pub fn content_height(&self, container_width: f32, item_count: usize) -> f32 {
        if item_count == 0 {
            return 0.0;
        }
        let cols = self.columns.max(1) as usize;
        let rows = item_count.div_ceil(cols);
        let cell_h = self.resolved_row_height(container_width);
        rows as f32 * cell_h + rows.saturating_sub(1) as f32 * self.row_gap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_query_evaluates_width_and_preferences() {
        let env = ViewportEnv {
            width: 800.0,
            height: 600.0,
            dark_mode: true,
            reduced_motion: false,
            scale_factor: 2.0,
        };
        let q = MediaQuery::new()
            .min_width(600.0)
            .max_width(1024.0)
            .dark_mode(true)
            .reduced_motion(false);
        assert!(q.matches(&env));
        assert!(!q.max_width(700.0).matches(&env));
        assert!(!q.dark_mode(false).matches(&env));
        assert!(!q.reduced_motion(true).matches(&env));
    }

    #[test]
    fn grid_template_auto_fit_cell_rect_and_content_height() {
        let grid = GridTemplate::auto_fit(640.0, 150.0, 12.0, 16.0, 100.0);
        assert_eq!(grid.columns, 4);

        let container = LayoutRect {
            x: 10.0,
            y: 20.0,
            width: 640.0,
            height: 500.0,
        };
        let c0 = grid.cell_rect(container, 0);
        let c1 = grid.cell_rect(container, 1);
        let c4 = grid.cell_rect(container, 4);
        assert_eq!(c0.x, 10.0);
        assert_eq!(c0.y, 20.0);
        assert!((c1.x - (c0.x + c0.width + 12.0)).abs() < 1e-4);
        assert!((c4.y - (c0.y + 100.0 + 16.0)).abs() < 1e-4);
        assert_eq!(grid.content_height(640.0, 0), 0.0);
        assert_eq!(grid.content_height(640.0, 5), 216.0);

        let square = grid.with_aspect_ratio(1.0);
        let sc = square.cell_rect(container, 0);
        assert!((sc.width - sc.height).abs() < 1e-4);
    }
}
