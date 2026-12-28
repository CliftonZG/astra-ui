//! Pad++ / Piccolo2D-inspired **Semantic Zoomable User Interface (ZUI)**.
//!
//! Instead of merely scaling pixels as [`Camera2D`](crate::ui_widgets::draw_ctx::Camera2D)
//! zooms in and out, semantic zoom switches an item's visual representation across
//! discrete Level-of-Detail ([`ZoomLevel`]) bands with hysteresis (no flicker near
//! thresholds) and smooth cross-fade alpha.

use crate::ui_widgets::draw_ctx::{Camera2D, DrawCtx};
use astra_render::Rect;

/// Semantic Level-of-Detail band selected from the active [`Camera2D`] zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ZoomLevel {
    /// Distant macro view (e.g., dot, pin, or cluster badge).
    Overview,
    /// Mid-distance summary (e.g., title + key metric or sparkline).
    Summary,
    /// Full interactive card, diagram, or waveform.
    Detail,
    /// Close-up micro view (e.g., editable cells, formulas, raw telemetry).
    Micro,
}

/// Zoom thresholds and hysteresis governing transitions between [`ZoomLevel`] bands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SemanticZoomPolicy {
    pub overview_max: f32,
    pub summary_max: f32,
    pub detail_max: f32,
    /// Hysteresis margin (as a fraction, e.g. `0.08` = 8%) preventing flicker around thresholds.
    pub hysteresis: f32,
}

impl Default for SemanticZoomPolicy {
    fn default() -> Self {
        Self {
            overview_max: 0.45,
            summary_max: 1.25,
            detail_max: 3.0,
            hysteresis: 0.08,
        }
    }
}

impl SemanticZoomPolicy {
    /// Classifies `zoom` into a [`ZoomLevel`], applying hysteresis against `previous` if provided.
    #[must_use]
    pub fn classify(&self, zoom: f32, previous: Option<ZoomLevel>) -> ZoomLevel {
        let h = self.hysteresis.clamp(0.0, 0.4);
        if let Some(prev) = previous {
            let keep = match prev {
                ZoomLevel::Overview => zoom <= self.overview_max * (1.0 + h),
                ZoomLevel::Summary => {
                    zoom >= self.overview_max * (1.0 - h) && zoom <= self.summary_max * (1.0 + h)
                }
                ZoomLevel::Detail => {
                    zoom >= self.summary_max * (1.0 - h) && zoom <= self.detail_max * (1.0 + h)
                }
                ZoomLevel::Micro => zoom >= self.detail_max * (1.0 - h),
            };
            if keep {
                return prev;
            }
        }

        if zoom < self.overview_max {
            ZoomLevel::Overview
        } else if zoom < self.summary_max {
            ZoomLevel::Summary
        } else if zoom < self.detail_max {
            ZoomLevel::Detail
        } else {
            ZoomLevel::Micro
        }
    }

    /// Returns a normalized progress `[0.0, 1.0]` within the active band for smooth LOD cross-fades.
    #[must_use]
    pub fn band_progress(&self, zoom: f32, level: ZoomLevel) -> f32 {
        match level {
            ZoomLevel::Overview => (zoom / self.overview_max.max(1e-4)).clamp(0.0, 1.0),
            ZoomLevel::Summary => ((zoom - self.overview_max)
                / (self.summary_max - self.overview_max).max(1e-4))
            .clamp(0.0, 1.0),
            ZoomLevel::Detail => ((zoom - self.summary_max)
                / (self.detail_max - self.summary_max).max(1e-4))
            .clamp(0.0, 1.0),
            ZoomLevel::Micro => ((zoom - self.detail_max) / self.detail_max.max(1e-4)).clamp(0.0, 1.0),
        }
    }
}

/// A world-space entity placed on a zoomable canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct ZuiNode<T> {
    pub id: String,
    pub world_x: f32,
    pub world_y: f32,
    pub world_w: f32,
    pub world_h: f32,
    pub data: T,
}

impl<T> ZuiNode<T> {
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        world_x: f32,
        world_y: f32,
        world_w: f32,
        world_h: f32,
        data: T,
    ) -> Self {
        Self {
            id: id.into(),
            world_x,
            world_y,
            world_w: world_w.max(1.0),
            world_h: world_h.max(1.0),
            data,
        }
    }

    /// Projects this node's world bounds into canvas-local pixel coordinates under `camera`.
    #[must_use]
    pub fn screen_rect(&self, camera: Camera2D, viewport: Rect) -> Rect {
        let (x0, y0) = camera.world_to_screen(self.world_x, self.world_y, viewport);
        let (x1, y1) = camera.world_to_screen(
            self.world_x + self.world_w,
            self.world_y + self.world_h,
            viewport,
        );
        Rect::new(x0 - viewport.x, y0 - viewport.y, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }

    /// Returns `true` if this node intersects the visible viewport (with optional pixel margin).
    #[must_use]
    pub fn is_visible(&self, camera: Camera2D, viewport: Rect, margin_px: f32) -> bool {
        let r = self.screen_rect(camera, viewport);
        r.x + r.width >= -margin_px
            && r.x <= viewport.width + margin_px
            && r.y + r.height >= -margin_px
            && r.y <= viewport.height + margin_px
    }
}

/// Frustum-culls `nodes`, resolves the semantic [`ZoomLevel`], and invokes `draw_node`
/// for each visible node with its canvas-local [`Rect`], active [`ZoomLevel`], and band progress.
///
/// Returns `(visible_count, resolved_level)`.
pub fn render_zui<T>(
    ctx: &mut DrawCtx<'_>,
    nodes: &[ZuiNode<T>],
    policy: SemanticZoomPolicy,
    previous_level: Option<ZoomLevel>,
    mut draw_node: impl FnMut(&mut DrawCtx<'_>, &ZuiNode<T>, Rect, ZoomLevel, f32),
) -> (usize, ZoomLevel) {
    let camera = ctx.camera.unwrap_or_default();
    let level = policy.classify(camera.zoom, previous_level);
    let progress = policy.band_progress(camera.zoom, level);
    let mut visible = 0_usize;

    for node in nodes {
        if !node.is_visible(camera, ctx.rect, 16.0) {
            continue;
        }
        let local_rect = node.screen_rect(camera, ctx.rect);
        draw_node(ctx, node, local_rect, level, progress);
        visible += 1;
    }

    (visible, level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::DisplayList;
    use astra_style_layout::Color;

    #[test]
    fn semantic_zoom_policy_hysteresis_prevents_boundary_flicker() {
        let p = SemanticZoomPolicy::default();
        assert_eq!(p.classify(0.2, None), ZoomLevel::Overview);
        assert_eq!(p.classify(0.8, None), ZoomLevel::Summary);
        assert_eq!(p.classify(2.0, None), ZoomLevel::Detail);
        assert_eq!(p.classify(4.0, None), ZoomLevel::Micro);

        // Slight overshoot across overview_max (0.45) stays Overview while inside 8% hysteresis
        assert_eq!(p.classify(0.47, Some(ZoomLevel::Overview)), ZoomLevel::Overview);
        // Past hysteresis (0.45 * 1.08 = 0.486) switches to Summary
        assert_eq!(p.classify(0.50, Some(ZoomLevel::Overview)), ZoomLevel::Summary);
    }

    #[test]
    fn render_zui_culls_offscreen_nodes_and_draws_visible_ones() {
        let nodes = vec![
            ZuiNode::new("in", -20.0, -20.0, 40.0, 40.0, "Center"),
            ZuiNode::new("far", 5000.0, 5000.0, 40.0, 40.0, "Offscreen"),
        ];
        let mut dl = DisplayList::new();
        let cam = Camera2D::new(0.0, 0.0, 2.0);
        let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 400.0, 300.0), &mut dl, Some(cam));

        let (visible, level) = render_zui(&mut ctx, &nodes, SemanticZoomPolicy::default(), None, |c, _n, r, _lvl, _p| {
            c.rounded_rect(r.x, r.y, r.width, r.height, 4.0, Color::rgba(0.2, 0.6, 1.0, 1.0));
        });

        assert_eq!(visible, 1);
        assert_eq!(level, ZoomLevel::Detail);
        assert_eq!(dl.len(), 1);
    }
}
