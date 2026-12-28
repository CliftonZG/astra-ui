//! Interactive whiteboard editor (`BoardEditor`): `Camera2D` pan/zoom, marquee
//! selection, Apple Freeform-style smart alignment snap guides, adaptive infinite
//! dot grid, and complete [`DrawCtx`] rendering of rough/crisp shapes, sticky notes,
//! frames, freehand ink ribbons, and anchored connectors.

use super::ink::build_ink_ribbon;
use super::rough::{
    append_rough_line, rough_diamond_stroke, rough_ellipse_stroke, rough_hachure_rect,
    rough_rect_stroke, solid_diamond_path, solid_ellipse_path, solid_rect_path, FillStyle,
};
use super::scene::{ArrowHead, BoardElement, BoardScene, BoardShape, ElementId};
use crate::ui_widgets::draw_ctx::{Camera2D, DrawCtx};
use astra_render::{hit_test_path, hit_test_stroke, FillRule, Rect, VectorPath};
use astra_style_layout::{Color, ThemeTokens};
use std::collections::BTreeSet;

/// Active whiteboard interaction tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BoardTool {
    #[default]
    Select,
    Hand,
    Rect,
    Diamond,
    Ellipse,
    StickyNote,
    Frame,
    Connector,
    Freehand,
    Text,
}

/// Live alignment guide line surfaced when dragging shapes near peers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapGuide {
    pub vertical: bool,
    /// World X (if `vertical`) or world Y (if horizontal).
    pub pos: f32,
    pub span_start: f32,
    pub span_end: f32,
}

/// Stateful Excalidraw / Apple Freeform whiteboard controller and renderer.
#[derive(Debug, Clone)]
pub struct BoardEditor {
    pub scene: BoardScene,
    pub camera: Camera2D,
    pub tool: BoardTool,
    pub selected: BTreeSet<ElementId>,
    pub snap_guides: Vec<SnapGuide>,
    pub show_grid: bool,
    pub grid_size: f32,
    pub snap_to_guides: bool,
}

impl Default for BoardEditor {
    fn default() -> Self {
        Self {
            scene: BoardScene::new(),
            camera: Camera2D::default(),
            tool: BoardTool::Select,
            selected: BTreeSet::new(),
            snap_guides: Vec::new(),
            show_grid: true,
            grid_size: 24.0,
            snap_to_guides: true,
        }
    }
}

impl BoardEditor {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Hit-tests world point `(wx, wy)` top-to-bottom across all elements (including
    /// exact polygon/ellipse hit-testing and connector stroke proximity).
    #[must_use]
    pub fn hit_test_world(&self, wx: f32, wy: f32) -> Option<ElementId> {
        for elem in self.scene.elements_sorted().into_iter().rev() {
            let hit = match &elem.shape {
                BoardShape::Diamond => {
                    let p = solid_diamond_path(
                        elem.rect.x,
                        elem.rect.y,
                        elem.rect.width,
                        elem.rect.height,
                    );
                    hit_test_path(&p, wx, wy, FillRule::NonZero, 4)
                }
                BoardShape::Ellipse => {
                    let p = solid_ellipse_path(
                        elem.rect.x + elem.rect.width * 0.5,
                        elem.rect.y + elem.rect.height * 0.5,
                        elem.rect.width * 0.5,
                        elem.rect.height * 0.5,
                    );
                    hit_test_path(&p, wx, wy, FillRule::NonZero, 8)
                }
                BoardShape::Connector { .. } => {
                    if let Some(pts) = self.scene.resolve_connector_points(elem) {
                        let mut p = VectorPath::new();
                        for (i, &(x, y)) in pts.iter().enumerate() {
                            if i == 0 {
                                p.move_to(x, y);
                            } else {
                                p.line_to(x, y);
                            }
                        }
                        hit_test_stroke(&p, wx, wy, (elem.stroke_width + 6.0).max(8.0), 8)
                    } else {
                        false
                    }
                }
                _ => {
                    wx >= elem.rect.x
                        && wx <= elem.rect.x + elem.rect.width
                        && wy >= elem.rect.y
                        && wy <= elem.rect.y + elem.rect.height
                }
            };
            if hit {
                return Some(elem.id);
            }
        }
        None
    }

    /// Selects all unlocked elements whose bounding boxes intersect `marquee_world`.
    pub fn select_in_marquee(&mut self, marquee_world: Rect) {
        self.selected.clear();
        for elem in self.scene.elements_sorted() {
            if elem.locked || matches!(elem.shape, BoardShape::Connector { .. }) {
                continue;
            }
            let r = elem.rect;
            let overlaps = r.x <= marquee_world.x + marquee_world.width
                && r.x + r.width >= marquee_world.x
                && r.y <= marquee_world.y + marquee_world.height
                && r.y + r.height >= marquee_world.y;
            if overlaps {
                self.selected.insert(elem.id);
            }
        }
    }

    /// Returns the combined world-space bounding box of all currently selected elements.
    #[must_use]
    pub fn selection_bounds(&self) -> Option<Rect> {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;

        for id in &self.selected {
            if let Some(e) = self.scene.get(*id) {
                min_x = min_x.min(e.rect.x);
                min_y = min_y.min(e.rect.y);
                max_x = max_x.max(e.rect.x + e.rect.width);
                max_y = max_y.max(e.rect.y + e.rect.height);
            }
        }
        if min_x.is_finite() {
            Some(Rect::new(min_x, min_y, max_x - min_x, max_y - min_y))
        } else {
            None
        }
    }

    /// Moves all selected unlocked elements by `(dx, dy)` in world coordinates, applying
    /// Apple Freeform-style smart alignment snapping against unselected peer shapes.
    pub fn move_selection(&mut self, dx: f32, dy: f32, snap_threshold: f32) -> &[SnapGuide] {
        self.snap_guides.clear();
        let Some(bounds) = self.selection_bounds() else {
            return &self.snap_guides;
        };

        let mut adj_dx = dx;
        let mut adj_dy = dy;

        if self.snap_to_guides && snap_threshold > 0.0 {
            let cand_x = [
                bounds.x + dx,
                bounds.x + bounds.width * 0.5 + dx,
                bounds.x + bounds.width + dx,
            ];
            let cand_y = [
                bounds.y + dy,
                bounds.y + bounds.height * 0.5 + dy,
                bounds.y + bounds.height + dy,
            ];

            let mut best_x_err = snap_threshold;
            let mut best_x_snap: Option<(f32, SnapGuide)> = None;
            let mut best_y_err = snap_threshold;
            let mut best_y_snap: Option<(f32, SnapGuide)> = None;

            for peer in self.scene.elements_sorted() {
                if self.selected.contains(&peer.id)
                    || matches!(peer.shape, BoardShape::Connector { .. })
                {
                    continue;
                }
                let pr = peer.rect;
                let peer_x = [pr.x, pr.x + pr.width * 0.5, pr.x + pr.width];
                let peer_y = [pr.y, pr.y + pr.height * 0.5, pr.y + pr.height];

                for cx in cand_x {
                    for px in peer_x {
                        let err = (px - cx).abs();
                        if err < best_x_err {
                            best_x_err = err;
                            let sy0 = pr.y.min(bounds.y + dy);
                            let sy1 = (pr.y + pr.height).max(bounds.y + bounds.height + dy);
                            best_x_snap = Some((
                                px - cx,
                                SnapGuide {
                                    vertical: true,
                                    pos: px,
                                    span_start: sy0,
                                    span_end: sy1,
                                },
                            ));
                        }
                    }
                }
                for cy in cand_y {
                    for py in peer_y {
                        let err = (py - cy).abs();
                        if err < best_y_err {
                            best_y_err = err;
                            let sx0 = pr.x.min(bounds.x + dx);
                            let sx1 = (pr.x + pr.width).max(bounds.x + bounds.width + dx);
                            best_y_snap = Some((
                                py - cy,
                                SnapGuide {
                                    vertical: false,
                                    pos: py,
                                    span_start: sx0,
                                    span_end: sx1,
                                },
                            ));
                        }
                    }
                }
            }

            if let Some((delta, guide)) = best_x_snap {
                adj_dx += delta;
                self.snap_guides.push(guide);
            }
            if let Some((delta, guide)) = best_y_snap {
                adj_dy += delta;
                self.snap_guides.push(guide);
            }
        }

        let ids: Vec<ElementId> = self.selected.iter().copied().collect();
        for id in ids {
            if let Some(elem) = self.scene.get_mut(id) {
                if !elem.locked {
                    elem.rect.x += adj_dx;
                    elem.rect.y += adj_dy;
                }
            }
        }
        &self.snap_guides
    }

    /// Renders the infinite grid, all whiteboard elements, selection handles, and smart snap guides.
    pub fn render(&self, ctx: &mut DrawCtx<'_>, theme: &ThemeTokens) {
        ctx.camera = Some(self.camera);
        ctx.clear(theme.background, 8.0);

        if self.show_grid {
            self.render_dot_grid(ctx, theme);
        }

        for elem in self.scene.elements_sorted() {
            self.render_element(ctx, elem, theme);
        }

        // Selection bounding box & 8 resize handles
        if let Some(sel) = self.selection_bounds() {
            let (x0, y0) = ctx.project(sel.x, sel.y);
            let (x1, y1) = ctx.project(sel.x + sel.width, sel.y + sel.height);
            let accent = theme.accent;
            ctx.line(x0, y0, x1, y0, 1.5, accent);
            ctx.line(x1, y0, x1, y1, 1.5, accent);
            ctx.line(x1, y1, x0, y1, 1.5, accent);
            ctx.line(x0, y1, x0, y0, 1.5, accent);

            let mx = (x0 + x1) * 0.5;
            let my = (y0 + y1) * 0.5;
            for (hx, hy) in [
                (x0, y0),
                (mx, y0),
                (x1, y0),
                (x1, my),
                (x1, y1),
                (mx, y1),
                (x0, y1),
                (x0, my),
            ] {
                ctx.rounded_rect(hx - 4.0, hy - 4.0, 8.0, 8.0, 2.0, accent);
            }
        }

        // Live smart alignment guides (Apple Freeform / Figma red snap lines)
        let snap_color = Color::rgba(0.96, 0.30, 0.42, 0.9);
        for g in &self.snap_guides {
            if g.vertical {
                ctx.world_line(g.pos, g.span_start, g.pos, g.span_end, 1.25, snap_color);
            } else {
                ctx.world_line(g.span_start, g.pos, g.span_end, g.pos, 1.25, snap_color);
            }
        }
    }

    fn render_dot_grid(&self, ctx: &mut DrawCtx<'_>, theme: &ThemeTokens) {
        let mut step = self.grid_size.max(8.0);
        while step * self.camera.zoom < 14.0 {
            step *= 2.0;
        }
        let (min_x, min_y) = self.camera.screen_to_world(ctx.rect.x, ctx.rect.y, ctx.rect);
        let (max_x, max_y) = self.camera.screen_to_world(
            ctx.rect.x + ctx.rect.width,
            ctx.rect.y + ctx.rect.height,
            ctx.rect,
        );
        let start_x = (min_x / step).floor() * step;
        let start_y = (min_y / step).floor() * step;
        let dot_col = Color::rgba(
            theme.foreground.r,
            theme.foreground.g,
            theme.foreground.b,
            0.16,
        );

        let mut gx = start_x;
        let mut count = 0_usize;
        while gx <= max_x && count < 1200 {
            let mut gy = start_y;
            while gy <= max_y && count < 1200 {
                ctx.world_circle(gx, gy, 1.2, dot_col);
                gy += step;
                count += 1;
            }
            gx += step;
        }
    }

    fn render_element(&self, ctx: &mut DrawCtx<'_>, elem: &BoardElement, theme: &ThemeTokens) {
        let (x0, y0) = ctx.project(elem.rect.x, elem.rect.y);
        let (x1, y1) = ctx.project(elem.rect.x + elem.rect.width, elem.rect.y + elem.rect.height);
        let w = (x1 - x0).max(1.0);
        let h = (y1 - y0).max(1.0);
        let sw = (elem.stroke_width * self.camera.zoom).clamp(1.0, 12.0);

        match &elem.shape {
            BoardShape::Rect { .. } => {
                match elem.rough.fill_style {
                    FillStyle::Solid => {
                        ctx.path_fill(&solid_rect_path(x0, y0, w, h), FillRule::NonZero, elem.fill_color);
                    }
                    FillStyle::Hachure | FillStyle::CrossHatch => {
                        let fill = rough_hachure_rect(x0, y0, w, h, elem.rough);
                        ctx.path_stroke(&fill, (sw * 0.65).max(1.0), elem.fill_color);
                    }
                    FillStyle::None => {}
                }
                let stroke = rough_rect_stroke(x0, y0, w, h, elem.rough);
                ctx.path_stroke(&stroke, sw, elem.stroke_color);
            }
            BoardShape::StickyNote => {
                ctx.rounded_rect(x0 + 3.0, y0 + 4.0, w, h, 4.0, Color::rgba(0.0, 0.0, 0.0, 0.22));
                ctx.rounded_rect(x0, y0, w, h, 4.0, elem.fill_color);
                let fold = (w.min(h) * 0.16).clamp(8.0, 18.0);
                ctx.line(x0 + w - fold, y0 + h, x0 + w, y0 + h - fold, 1.5, elem.stroke_color);
            }
            BoardShape::Frame { title } => {
                ctx.rounded_rect(x0, y0, w, h, 8.0, Color::rgba(theme.surface.r, theme.surface.g, theme.surface.b, 0.35));
                let border = rough_rect_stroke(x0, y0, w, h, elem.rough);
                ctx.path_stroke(&border, 1.5, elem.stroke_color);
                ctx.text(x0 + 6.0, (y0 - 20.0).max(0.0), w, 18.0, title.clone(), 12.0, theme.foreground);
            }
            BoardShape::Diamond => {
                if elem.rough.fill_style != FillStyle::None {
                    ctx.path_fill(&solid_diamond_path(x0, y0, w, h), FillRule::NonZero, elem.fill_color);
                }
                let stroke = rough_diamond_stroke(x0, y0, w, h, elem.rough);
                ctx.path_stroke(&stroke, sw, elem.stroke_color);
            }
            BoardShape::Ellipse => {
                let cx = x0 + w * 0.5;
                let cy = y0 + h * 0.5;
                if elem.rough.fill_style != FillStyle::None {
                    ctx.path_fill(&solid_ellipse_path(cx, cy, w * 0.5, h * 0.5), FillRule::NonZero, elem.fill_color);
                }
                let stroke = rough_ellipse_stroke(cx, cy, w * 0.5, h * 0.5, elem.rough);
                ctx.path_stroke(&stroke, sw, elem.stroke_color);
            }
            BoardShape::Freehand { samples, ink } => {
                let screen_samples: Vec<_> = samples
                    .iter()
                    .map(|s| {
                        let (sx, sy) = ctx.project(s.x, s.y);
                        super::ink::InkSample::new(sx, sy, s.pressure, s.time_secs)
                    })
                    .collect();
                let mut scaled_ink = *ink;
                scaled_ink.size = (ink.size * self.camera.zoom).max(1.5);
                let ribbon = build_ink_ribbon(&screen_samples, scaled_ink);
                ctx.path_fill(&ribbon, FillRule::NonZero, elem.stroke_color);
            }
            BoardShape::Connector { end_head, .. } => {
                if let Some(pts) = self.scene.resolve_connector_points(elem) {
                    let screen_pts: Vec<(f32, f32)> = pts.iter().map(|&(px, py)| ctx.project(px, py)).collect();
                    let mut p = VectorPath::new();
                    for seg in screen_pts.windows(2) {
                        append_rough_line(&mut p, seg[0].0, seg[0].1, seg[1].0, seg[1].1, elem.rough);
                    }
                    ctx.path_stroke(&p, sw, elem.stroke_color);
                    if *end_head == ArrowHead::Arrow && screen_pts.len() >= 2 {
                        let a = screen_pts[screen_pts.len() - 2];
                        let b = screen_pts[screen_pts.len() - 1];
                        ctx.arrow(a.0, a.1, b.0, b.1, sw, elem.stroke_color);
                    }
                }
            }
            BoardShape::Text { font_size } => {
                ctx.text(x0, y0, w, h, elem.label.clone(), (*font_size * self.camera.zoom).max(10.0), elem.stroke_color);
                return;
            }
        }

        if !elem.label.is_empty() {
            ctx.text(
                x0 + 8.0,
                y0 + h * 0.5 - 8.0,
                (w - 16.0).max(16.0),
                20.0,
                elem.label.clone(),
                13.0,
                theme.foreground,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::rough::RoughStyle;
    use astra_render::DisplayList;

    #[test]
    fn board_editor_snaps_to_peer_alignment_guides_and_renders() {
        let mut ed = BoardEditor::new();
        let a = ed.scene.add_element(
            Rect::new(0.0, 0.0, 100.0, 60.0),
            BoardShape::Rect { radius: 6.0 },
            "Box A",
            Color::rgba(0.9, 0.9, 0.9, 1.0),
            Color::rgba(0.2, 0.5, 0.8, 1.0),
            RoughStyle::sketchy(10),
        );
        let b = ed.scene.add_element(
            Rect::new(150.0, 90.0, 100.0, 60.0),
            BoardShape::StickyNote,
            "Idea",
            Color::rgba(0.1, 0.1, 0.1, 1.0),
            Color::rgba(0.98, 0.88, 0.45, 1.0),
            RoughStyle::crisp(),
        );

        assert_eq!(ed.hit_test_world(50.0, 30.0), Some(a));
        ed.selected.insert(b);

        // Drag B horizontally to x = 4.0 (within 8px snap threshold of A's left edge x = 0.0)
        let guides = ed.move_selection(-146.0, 0.0, 8.0);
        assert!(!guides.is_empty());
        assert!((ed.scene.get(b).unwrap().rect.x - 0.0).abs() < 1e-3);

        let mut dl = DisplayList::new();
        let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 600.0, 400.0), &mut dl, None);
        ed.render(&mut ctx, &ThemeTokens::dark());
        assert!(!dl.is_empty());
    }
}
