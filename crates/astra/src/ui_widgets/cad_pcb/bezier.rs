//! Precision CAD Cubic Bezier Vector Pen, Grid/Ortho Snap, and Dimension Callouts.

use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};

/// 2D CAD coordinate in canvas pixels / mm units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CadPoint {
    pub x: f32,
    pub y: f32,
}

impl CadPoint {
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub fn distance(self, other: Self) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// Cubic Bezier anchor with incoming and outgoing tangent handles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BezierAnchor {
    pub pos: CadPoint,
    pub handle_in: CadPoint,
    pub handle_out: CadPoint,
}

/// Parametric dimension callout rendered between two CAD points.
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionCallout {
    pub start: CadPoint,
    pub end: CadPoint,
    pub label: String,
}

/// Stateful precision vector / CAD canvas model.
#[derive(Debug, Clone)]
pub struct CadVectorState {
    pub anchors: Vec<BezierAnchor>,
    pub closed: bool,
    pub selected_anchor: Option<usize>,
    pub grid_snap: f32,
    pub ortho_lock: bool,
    pub dimensions: Vec<DimensionCallout>,
}

impl CadVectorState {
    #[must_use]
    pub fn new(anchors: Vec<BezierAnchor>) -> Self {
        let selected_anchor = if anchors.is_empty() { None } else { Some(0) };
        Self {
            anchors,
            closed: false,
            selected_anchor,
            grid_snap: 16.0,
            ortho_lock: false,
            dimensions: Vec::new(),
        }
    }

    /// Moves anchor `idx` to `target` (applying grid snap + optional ortho lock) and translates its handles.
    pub fn move_anchor(&mut self, idx: usize, target: CadPoint) -> bool {
        let prev = if self.ortho_lock && idx > 0 {
            self.anchors.get(idx - 1).map(|a| a.pos)
        } else {
            None
        };
        let snapped = snap_point(target, self.grid_snap, prev);
        let Some(a) = self.anchors.get_mut(idx) else {
            return false;
        };
        let dx = snapped.x - a.pos.x;
        let dy = snapped.y - a.pos.y;
        a.pos = snapped;
        a.handle_in = CadPoint::new(a.handle_in.x + dx, a.handle_in.y + dy);
        a.handle_out = CadPoint::new(a.handle_out.x + dx, a.handle_out.y + dy);
        true
    }
}

/// Evaluates a cubic Bezier curve at parameter `t` in `[0.0, 1.0]`.
#[must_use]
pub fn eval_cubic_bezier(p0: CadPoint, p1: CadPoint, p2: CadPoint, p3: CadPoint, t: f32) -> CadPoint {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    let uuu = uu * u;
    let ttt = tt * t;
    CadPoint::new(
        uuu * p0.x + 3.0 * uu * t * p1.x + 3.0 * u * tt * p2.x + ttt * p3.x,
        uuu * p0.y + 3.0 * uu * t * p1.y + 3.0 * u * tt * p2.y + ttt * p3.y,
    )
}

/// Snaps `pt` to `grid` spacing and optionally constrains orthogonally to `ortho_ref`.
#[must_use]
pub fn snap_point(pt: CadPoint, grid: f32, ortho_ref: Option<CadPoint>) -> CadPoint {
    let mut x = if grid > 0.0 { (pt.x / grid).round() * grid } else { pt.x };
    let mut y = if grid > 0.0 { (pt.y / grid).round() * grid } else { pt.y };
    if let Some(r) = ortho_ref {
        if (x - r.x).abs() >= (y - r.y).abs() {
            y = r.y;
        } else {
            x = r.x;
        }
    }
    CadPoint::new(x, y)
}

/// Hit-tests `(x, y)` against Bezier anchor control points.
#[must_use]
pub fn hit_test_anchor(state: &CadVectorState, x: f32, y: f32) -> Option<usize> {
    let p = CadPoint::new(x, y);
    state
        .anchors
        .iter()
        .enumerate()
        .find(|(_, a)| a.pos.distance(p) <= 12.0)
        .map(|(i, _)| i)
}

/// Paints the precision CAD grid, cubic Bezier path, tangent handles, and dimension callouts.
pub fn paint_cad_vector_canvas(ctx: &mut DrawCtx<'_>, state: &CadVectorState, theme: &ThemeTokens) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.05, 0.07, 0.10, 1.0), 8.0);

    // Engineering grid.
    let step = state.grid_snap.max(8.0);
    let minor = Color::rgba(0.16, 0.20, 0.28, 0.45);
    let mut gx = step;
    while gx < w {
        ctx.line(gx, 0.0, gx, h, 1.0, minor);
        gx += step;
    }
    let mut gy = step;
    while gy < h {
        ctx.line(0.0, gy, w, gy, 1.0, minor);
        gy += step;
    }

    // Cubic Bezier segments.
    let curve_col = Color::rgba(0.32, 0.82, 0.96, 0.98);
    let n = state.anchors.len();
    let seg_count = if state.closed && n >= 2 { n } else { n.saturating_sub(1) };
    for i in 0..seg_count {
        let a = state.anchors[i];
        let b = state.anchors[(i + 1) % n];
        let mut prev = a.pos;
        for s in 1..=20 {
            let t = s as f32 / 20.0;
            let next = eval_cubic_bezier(a.pos, a.handle_out, b.handle_in, b.pos, t);
            ctx.line(prev.x, prev.y, next.x, next.y, 2.2, curve_col);
            prev = next;
        }
    }

    // Tangent handles & anchor points.
    let handle_col = Color::rgba(0.96, 0.68, 0.24, 0.85);
    for (i, a) in state.anchors.iter().enumerate() {
        ctx.line(a.handle_in.x, a.handle_in.y, a.pos.x, a.pos.y, 1.0, handle_col);
        ctx.line(a.pos.x, a.pos.y, a.handle_out.x, a.handle_out.y, 1.0, handle_col);
        ctx.circle(a.handle_in.x, a.handle_in.y, 3.0, handle_col);
        ctx.circle(a.handle_out.x, a.handle_out.y, 3.0, handle_col);

        let anchor_col = if state.selected_anchor == Some(i) { theme.accent } else { Color::WHITE };
        ctx.rounded_rect(a.pos.x - 4.5, a.pos.y - 4.5, 9.0, 9.0, 2.0, anchor_col);
    }

    // Dimension callouts.
    let dim_col = Color::rgba(0.62, 0.90, 0.56, 0.90);
    for d in &state.dimensions {
        ctx.line(d.start.x, d.start.y, d.end.x, d.end.y, 1.2, dim_col);
        ctx.circle(d.start.x, d.start.y, 2.5, dim_col);
        ctx.circle(d.end.x, d.end.y, 2.5, dim_col);
        let mx = (d.start.x + d.end.x) * 0.5;
        let my = (d.start.y + d.end.y) * 0.5 - 14.0;
        ctx.text(mx - 24.0, my, 80.0, 14.0, &d.label, 10.5, dim_col);
    }

    // HUD readout.
    let hud = format!(
        "Grid: {:.0}px  •  Ortho: {}  •  Anchors: {}",
        state.grid_snap,
        if state.ortho_lock { "ON" } else { "OFF" },
        state.anchors.len()
    );
    ctx.text(10.0, 6.0, 320.0, 16.0, hud, 10.5, Color::rgba(0.76, 0.82, 0.90, 1.0));
}
