//! Ergonomic 2D canvas drawing context ([`DrawCtx`]) and pan/zoom [`Camera2D`].
//!
//! Eliminates verbose `DrawCommand` boilerplate and unlocks interactive pan/zoom
//! whiteboards, node graphs, simulations, maps, circuits, waveforms, and plots.

use crate::ui_widgets::canvas_paint::canvas_view;
use astra_render::{
    translate_path, ColorRgba, DisplayList, DrawCommand, FillRule, MotionPose, Rect, Scale9Grid,
    ShapeTween,
    StrokeCap, StrokeJoin, TextAlign, TextWeightStyle, VectorPath,
};
use astra_style_layout::Color;
use astra_widgets::Canvas;

#[inline]
const fn rgba(c: Color) -> ColorRgba {
    ColorRgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

/// Interactive 2D camera supporting cursor-anchored zoom, pan, and world/screen projection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera2D {
    pub center_x: f32,
    pub center_y: f32,
    /// Pixels per world unit.
    pub zoom: f32,
    pub min_zoom: f32,
    pub max_zoom: f32,
}

impl Default for Camera2D {
    fn default() -> Self {
        Self {
            center_x: 0.0,
            center_y: 0.0,
            zoom: 1.0,
            min_zoom: 0.05,
            max_zoom: 200.0,
        }
    }
}

impl Camera2D {
    #[must_use]
    pub fn new(center_x: f32, center_y: f32, zoom: f32) -> Self {
        Self {
            center_x,
            center_y,
            zoom: zoom.clamp(0.05, 200.0),
            ..Self::default()
        }
    }

    /// Projects world coordinates `(wx, wy)` into viewport pixels inside `rect`.
    #[must_use]
    pub fn world_to_screen(&self, wx: f32, wy: f32, rect: Rect) -> (f32, f32) {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        (
            cx + (wx - self.center_x) * self.zoom,
            cy + (wy - self.center_y) * self.zoom,
        )
    }

    /// Unprojects viewport pixels `(sx, sy)` inside `rect` back into world coordinates.
    #[must_use]
    pub fn screen_to_world(&self, sx: f32, sy: f32, rect: Rect) -> (f32, f32) {
        let cx = rect.x + rect.width * 0.5;
        let cy = rect.y + rect.height * 0.5;
        let z = self.zoom.max(f32::EPSILON);
        (self.center_x + (sx - cx) / z, self.center_y + (sy - cy) / z)
    }

    /// Pans the camera by a screen-space pointer drag delta `(dx, dy)`.
    pub fn pan_screen(&mut self, dx: f32, dy: f32) {
        let z = self.zoom.max(f32::EPSILON);
        self.center_x -= dx / z;
        self.center_y -= dy / z;
    }

    /// Zooms by multiplicative `factor` while keeping the world point under `(sx, sy)` stationary.
    pub fn zoom_at(&mut self, factor: f32, sx: f32, sy: f32, rect: Rect) {
        let (before_x, before_y) = self.screen_to_world(sx, sy, rect);
        self.zoom = (self.zoom * factor).clamp(self.min_zoom, self.max_zoom);
        let (after_x, after_y) = self.screen_to_world(sx, sy, rect);
        self.center_x += before_x - after_x;
        self.center_y += before_y - after_y;
    }

    /// Fits the camera so `[min_x..max_x] × [min_y..max_y]` fills `rect` with `padding_px`.
    pub fn fit_bounds(
        &mut self,
        min_x: f32,
        max_x: f32,
        min_y: f32,
        max_y: f32,
        rect: Rect,
        padding_px: f32,
    ) {
        self.center_x = (min_x + max_x) * 0.5;
        self.center_y = (min_y + max_y) * 0.5;
        let avail_w = (rect.width - padding_px * 2.0).max(1.0);
        let avail_h = (rect.height - padding_px * 2.0).max(1.0);
        let span_x = (max_x - min_x).abs().max(1e-4);
        let span_y = (max_y - min_y).abs().max(1e-4);
        self.zoom = (avail_w / span_x)
            .min(avail_h / span_y)
            .clamp(self.min_zoom, self.max_zoom);
    }
}

/// Immediate-style 2D drawing facade over [`DisplayList`] with optional [`Camera2D`] transforms.
pub struct DrawCtx<'a> {
    pub rect: Rect,
    pub dl: &'a mut DisplayList,
    pub camera: Option<Camera2D>,
}

impl<'a> DrawCtx<'a> {
    pub fn new(rect: Rect, dl: &'a mut DisplayList, camera: Option<Camera2D>) -> Self {
        Self { rect, dl, camera }
    }

    /// Fills the canvas background with a rounded rectangle.
    pub fn clear(&mut self, color: Color, radius: f32) {
        self.dl.push(DrawCommand::RoundedRect {
            rect: self.rect,
            radius,
            color: rgba(color),
        });
    }

    /// Draws a filled rounded rectangle in canvas-local pixel coordinates.
    pub fn rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        self.dl.push(DrawCommand::RoundedRect {
            rect: Rect::new(self.rect.x + x, self.rect.y + y, w, h),
            radius,
            color: rgba(color),
        });
    }

    /// Draws a filled circle in canvas-local pixel coordinates.
    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, color: Color) {
        let r = radius.max(0.5);
        self.rounded_rect(cx - r, cy - r, r * 2.0, r * 2.0, r, color);
    }

    /// Draws a crisp 1px hairline in canvas-local coordinates.
    pub fn hairline(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, color: Color) {
        self.dl.push(DrawCommand::Hairline {
            x0: self.rect.x + x0,
            y0: self.rect.y + y0,
            x1: self.rect.x + x1,
            y1: self.rect.y + y1,
            color: rgba(color),
        });
    }

    /// Draws a stroked line segment in canvas-local coordinates.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Color) {
        let mut p = VectorPath::new();
        p.move_to(self.rect.x + x0, self.rect.y + y0)
            .line_to(self.rect.x + x1, self.rect.y + y1);
        self.dl.push(DrawCommand::PathStroke {
            path: p,
            width,
            cap: StrokeCap::Round,
            join: StrokeJoin::Round,
            color: rgba(color),
        });
    }

    /// Draws a directed arrow from `(x0, y0)` to `(x1, y1)` in canvas-local coordinates.
    pub fn arrow(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Color) {
        self.line(x0, y0, x1, y1, width, color);
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1.0 {
            return;
        }
        let ux = dx / len;
        let uy = dy / len;
        let head = (width * 3.5).clamp(6.0, 14.0);
        let wing = head * 0.5;
        let bx = x1 - ux * head;
        let by = y1 - uy * head;
        self.line(x1, y1, bx - uy * wing, by + ux * wing, width, color);
        self.line(x1, y1, bx + uy * wing, by - ux * wing, width, color);
    }

    /// Draws a stroked polyline through canvas-local `(x, y)` points.
    pub fn polyline(&mut self, pts: &[(f32, f32)], width: f32, color: Color) {
        if pts.len() < 2 {
            return;
        }
        let mut p = VectorPath::new();
        for (i, &(x, y)) in pts.iter().enumerate() {
            let sx = self.rect.x + x;
            let sy = self.rect.y + y;
            if i == 0 {
                p.move_to(sx, sy);
            } else {
                p.line_to(sx, sy);
            }
        }
        self.dl.push(DrawCommand::PathStroke {
            path: p,
            width,
            cap: StrokeCap::Round,
            join: StrokeJoin::Round,
            color: rgba(color),
        });
    }

    /// Draws aligned text in canvas-local coordinates.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: impl Into<String>,
        size: f32,
        color: Color,
    ) {
        self.dl.push(DrawCommand::AlignedTextRun {
            rect: Rect::new(self.rect.x + x, self.rect.y + y, w, h),
            text: text.into(),
            font_size: size,
            style: TextWeightStyle::Sans,
            align: TextAlign::Start,
            color: rgba(color),
        });
    }

    /// Draws horizontally centered text in canvas-local coordinates.
    #[allow(clippy::too_many_arguments)]
    pub fn text_center(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: impl Into<String>,
        size: f32,
        color: Color,
    ) {
        self.dl.push(DrawCommand::AlignedTextRun {
            rect: Rect::new(self.rect.x + x, self.rect.y + y, w, h),
            text: text.into(),
            font_size: size,
            style: TextWeightStyle::Sans,
            align: TextAlign::Center,
            color: rgba(color),
        });
    }

    /// Draws right-aligned text in canvas-local coordinates.
    #[allow(clippy::too_many_arguments)]
    pub fn text_right(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: impl Into<String>,
        size: f32,
        color: Color,
    ) {
        self.dl.push(DrawCommand::AlignedTextRun {
            rect: Rect::new(self.rect.x + x, self.rect.y + y, w, h),
            text: text.into(),
            font_size: size,
            style: TextWeightStyle::Sans,
            align: TextAlign::End,
            color: rgba(color),
        });
    }

    /// Projects a world-space point through the attached [`Camera2D`] (or identity if none).
    #[must_use]
    pub fn project(&self, wx: f32, wy: f32) -> (f32, f32) {
        match self.camera {
            Some(cam) => {
                let (sx, sy) = cam.world_to_screen(wx, wy, self.rect);
                (sx - self.rect.x, sy - self.rect.y)
            }
            None => (wx, wy),
        }
    }

    /// Draws a filled circle at world coordinates `(wx, wy)` with screen radius `radius_px`.
    pub fn world_circle(&mut self, wx: f32, wy: f32, radius_px: f32, color: Color) {
        let (x, y) = self.project(wx, wy);
        self.circle(x, y, radius_px, color);
    }

    /// Draws a stroked line between two world coordinates.
    pub fn world_line(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        width: f32,
        color: Color,
    ) {
        let (sx0, sy0) = self.project(x0, y0);
        let (sx1, sy1) = self.project(x1, y1);
        self.line(sx0, sy0, sx1, sy1, width, color);
    }

    /// Draws a directed arrow between two world coordinates.
    pub fn world_arrow(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        width: f32,
        color: Color,
    ) {
        let (sx0, sy0) = self.project(x0, y0);
        let (sx1, sy1) = self.project(x1, y1);
        self.arrow(sx0, sy0, sx1, sy1, width, color);
    }

    /// Fills a canvas-local [`VectorPath`] using `fill_rule`.
    pub fn path_fill(&mut self, path: &VectorPath, fill_rule: FillRule, color: Color) {
        let translated = translate_path(path, self.rect.x, self.rect.y);
        self.dl.push(DrawCommand::PathFill {
            path: translated,
            fill_rule,
            color: rgba(color),
        });
    }

    /// Strokes a canvas-local [`VectorPath`] with rounded caps and joins.
    pub fn path_stroke(&mut self, path: &VectorPath, width: f32, color: Color) {
        let translated = translate_path(path, self.rect.x, self.rect.y);
        self.dl.push(DrawCommand::PathStroke {
            path: translated,
            width,
            cap: StrokeCap::Round,
            join: StrokeJoin::Round,
            color: rgba(color),
        });
    }

    /// Renders a filled [`ShapeTween`] morphed to progress `t` in `[0.0, 1.0]`.
    pub fn shape_tween_fill(&mut self, tween: &ShapeTween, t: f32, color: Color) {
        let morphed = tween.morph(t);
        self.path_fill(&morphed, FillRule::NonZero, color);
    }

    /// Renders a stroked [`ShapeTween`] morphed to progress `t` in `[0.0, 1.0]`.
    pub fn shape_tween_stroke(&mut self, tween: &ShapeTween, t: f32, width: f32, color: Color) {
        let morphed = tween.morph(t);
        self.path_stroke(&morphed, width, color);
    }

    /// Draws a directional triangle marker positioned and rotated to `pose` ("Orient to path").
    pub fn oriented_marker(&mut self, pose: MotionPose, size: f32, color: Color) {
        let r = size.max(2.0);
        let (sin_a, cos_a) = pose.angle_rad.sin_cos();
        let rot = |lx: f32, ly: f32| (pose.x + lx * cos_a - ly * sin_a, pose.y + lx * sin_a + ly * cos_a);
        let tip = rot(r, 0.0);
        let left = rot(-r * 0.75, -r * 0.6);
        let right = rot(-r * 0.75, r * 0.6);
        let mut tri = VectorPath::new();
        tri.move_to(tip.0, tip.1)
            .line_to(left.0, left.1)
            .line_to(right.0, right.1)
            .close();
        self.path_fill(&tri, FillRule::NonZero, color);
    }

    /// Warps a canvas-local [`VectorPath`] from `src` to `dst` using 9-slice scaling and fills it.
    pub fn scale9_path_fill(
        &mut self,
        path: &VectorPath,
        src: Rect,
        grid: Scale9Grid,
        dst: Rect,
        color: Color,
    ) {
        let warped = grid.warp_path(path, src, dst);
        self.path_fill(&warped, FillRule::NonZero, color);
    }

    /// Warps a canvas-local [`VectorPath`] from `src` to `dst` using 9-slice scaling and strokes it.
    pub fn scale9_path_stroke(
        &mut self,
        path: &VectorPath,
        src: Rect,
        grid: Scale9Grid,
        dst: Rect,
        width: f32,
        color: Color,
    ) {
        let warped = grid.warp_path(path, src, dst);
        self.path_stroke(&warped, width, color);
    }
}

/// Builds a named [`Canvas`] using the ergonomic [`DrawCtx`] facade and optional [`Camera2D`].
#[must_use]
pub fn draw_canvas(
    name: impl Into<String>,
    width: f32,
    height: f32,
    camera: Option<Camera2D>,
    paint: impl Fn(&mut DrawCtx<'_>) + 'static,
) -> Canvas {
    canvas_view(name, width, height, move |rect, dl| {
        let mut ctx = DrawCtx::new(rect, dl, camera);
        paint(&mut ctx);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_zoom_at_keeps_anchor_world_point_stationary() {
        let rect = Rect::new(0.0, 0.0, 400.0, 300.0);
        let mut cam = Camera2D::new(10.0, -5.0, 2.0);
        let before = cam.screen_to_world(310.0, 90.0, rect);
        cam.zoom_at(2.5, 310.0, 90.0, rect);
        let after = cam.screen_to_world(310.0, 90.0, rect);
        assert!((before.0 - after.0).abs() < 1e-4);
        assert!((before.1 - after.1).abs() < 1e-4);
    }

    #[test]
    fn draw_ctx_renders_shape_tween_and_oriented_marker() {
        use astra_render::MotionGuide;

        let mut a = VectorPath::new();
        a.move_to(0.0, 0.0).line_to(40.0, 0.0).line_to(20.0, 40.0).close();
        let mut b = VectorPath::new();
        b.move_to(0.0, 0.0).line_to(40.0, 0.0).line_to(40.0, 40.0).line_to(0.0, 40.0).close();

        let tween = ShapeTween::from_paths(&a, &b, 16, true);
        let guide = MotionGuide::from_path(&b, 8);
        let pose = guide.sample(0.25);

        let mut dl = DisplayList::new();
        let mut ctx = DrawCtx::new(Rect::new(10.0, 20.0, 200.0, 200.0), &mut dl, None);
        ctx.shape_tween_fill(&tween, 0.5, Color::rgba(0.2, 0.6, 1.0, 1.0));
        ctx.oriented_marker(pose, 8.0, Color::rgba(1.0, 0.4, 0.2, 1.0));

        ctx.scale9_path_stroke(&b, Rect::new(0.0, 0.0, 40.0, 40.0), Scale9Grid::uniform(8.0), Rect::new(0.0, 0.0, 120.0, 60.0), 2.0, Color::rgba(0.9, 0.9, 0.9, 1.0));
        assert_eq!(dl.len(), 3);
        assert!(matches!(dl.commands[0], DrawCommand::PathFill { .. }));
        assert!(matches!(dl.commands[1], DrawCommand::PathFill { .. }));
    }
}
