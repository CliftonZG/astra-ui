//! Before/After curtain wipe slider and Subway/Metro route stepper widgets.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::View;

/// Configuration for a before/after split curtain comparison surface.
#[derive(Debug, Clone)]
pub struct CurtainSpec {
    /// Split ratio in `0.0..=1.0`.
    pub split: f32,
    pub before_label: String,
    pub after_label: String,
    pub before_color: Color,
    pub after_color: Color,
    pub accent: Color,
}

impl Default for CurtainSpec {
    fn default() -> Self {
        Self {
            split: 0.5,
            before_label: "BEFORE".into(),
            after_label: "AFTER".into(),
            before_color: Color::rgba(0.18, 0.20, 0.26, 1.0),
            after_color: Color::rgba(0.12, 0.28, 0.36, 1.0),
            accent: Color::rgba(0.95, 0.96, 0.98, 1.0),
        }
    }
}

/// Paints a split before/after comparison canvas with draggable divider line and grab handle.
pub fn paint_before_after_curtain(ctx: &mut DrawCtx<'_>, spec: &CurtainSpec) {
    let rect = ctx.rect;
    let t = spec.split.clamp(0.04, 0.96);
    let sx = rect.width * t;

    ctx.clear(spec.after_color, 10.0);
    ctx.rounded_rect(0.0, 0.0, sx, rect.height, 10.0, spec.before_color);

    // Subtle visual comparison bands so the wipe delta is immediately legible.
    let mid_y = rect.height * 0.5;
    ctx.rounded_rect(18.0, mid_y - 26.0, (sx - 28.0).max(0.0), 52.0, 8.0, Color::rgba(1.0, 1.0, 1.0, 0.08));
    let right_w = (rect.width - sx - 28.0).max(0.0);
    if right_w > 4.0 {
        ctx.rounded_rect(sx + 10.0, mid_y - 26.0, right_w, 52.0, 8.0, Color::rgba(0.28, 0.85, 0.72, 0.24));
    }

    // Labels.
    ctx.rounded_rect(10.0, 10.0, 64.0, 20.0, 5.0, Color::rgba(0.0, 0.0, 0.0, 0.45));
    ctx.text(10.0, 10.0, 64.0, 20.0, &spec.before_label, 10.0, Color::rgba(0.92, 0.94, 0.96, 1.0));
    ctx.rounded_rect(rect.width - 74.0, 10.0, 64.0, 20.0, 5.0, Color::rgba(0.0, 0.0, 0.0, 0.45));
    ctx.text(rect.width - 74.0, 10.0, 64.0, 20.0, &spec.after_label, 10.0, Color::rgba(0.92, 0.94, 0.96, 1.0));

    // Vertical wipe divider + circular grab handle.
    ctx.rounded_rect(sx - 1.0, 0.0, 2.0, rect.height, 1.0, spec.accent);
    ctx.circle(sx, mid_y, 13.0, spec.accent);
    ctx.circle(sx, mid_y, 10.0, Color::rgba(0.14, 0.16, 0.20, 1.0));
    ctx.text(sx - 10.0, mid_y - 7.0, 20.0, 14.0, "↔", 11.0, spec.accent);
}

/// Interactive before/after curtain slider supporting click and horizontal drag.
pub fn before_after_curtain_view(
    id: impl Into<String>,
    width: f32,
    height: f32,
    spec: CurtainSpec,
    mut on_change: impl FnMut(f32) + 'static,
) -> impl View {
    interactive_canvas_view(
        id,
        width.max(120.0),
        height.max(80.0),
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_before_after_curtain(&mut ctx, &spec);
        },
        move |ev| {
            if let CanvasPointerEvent::Down { x, rect, .. }
            | CanvasPointerEvent::Drag { x, rect, .. } = ev
            {
                let next = (x / rect.width.max(1.0)).clamp(0.04, 0.96);
                on_change(next);
            }
        },
    )
}

/// Status of a milestone node in a subway/metro route stepper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopStatus {
    Completed,
    Active,
    Pending,
    Error,
}

/// Single milestone stop on a metro/subway route stepper.
#[derive(Debug, Clone)]
pub struct SubwayStop {
    pub label: String,
    pub status: StopStatus,
    /// `0` = main trunk line, `1` = parallel branch lane.
    pub lane: u8,
}

/// Paints a metro-map style connected stepper with optional branch lanes.
pub fn paint_subway_stepper(ctx: &mut DrawCtx<'_>, stops: &[SubwayStop], theme: &ThemeTokens) {
    let rect = ctx.rect;
    ctx.clear(theme.surface, 10.0);
    if stops.is_empty() {
        return;
    }
    let pad_x = 38.0_f32.min(rect.width * 0.12);
    let usable_w = (rect.width - pad_x * 2.0).max(20.0);
    let main_y = rect.height * 0.42;
    let branch_y = rect.height * 0.72;
    let n = stops.len();

    let pos_for = |i: usize, lane: u8| -> (f32, f32) {
        let frac = if n <= 1 { 0.5 } else { i as f32 / (n - 1) as f32 };
        let x = pad_x + usable_w * frac;
        let y = if lane == 0 { main_y } else { branch_y };
        (x, y)
    };

    // Draw connecting track segments.
    for i in 0..n.saturating_sub(1) {
        let (x0, y0) = pos_for(i, stops[i].lane);
        let (x1, y1) = pos_for(i + 1, stops[i + 1].lane);
        let track_col = match stops[i].status {
            StopStatus::Completed => theme.success(),
            StopStatus::Active => theme.accent,
            StopStatus::Error => theme.danger(),
            StopStatus::Pending => Color::rgba(theme.foreground.r, theme.foreground.g, theme.foreground.b, 0.22),
        };
        ctx.line(x0, y0, x1, y1, 3.5, track_col);
    }

    // Draw station rings and labels.
    for (i, stop) in stops.iter().enumerate() {
        let (x, y) = pos_for(i, stop.lane);
        let col = match stop.status {
            StopStatus::Completed => theme.success(),
            StopStatus::Active => theme.accent,
            StopStatus::Error => theme.danger(),
            StopStatus::Pending => Color::rgba(theme.foreground.r, theme.foreground.g, theme.foreground.b, 0.35),
        };
        if stop.status == StopStatus::Active {
            ctx.circle(x, y, 13.0, Color::rgba(col.r, col.g, col.b, 0.24));
        }
        ctx.circle(x, y, 9.0, col);
        ctx.circle(x, y, 4.5, theme.surface);
        ctx.text(x - 36.0, y + 12.0, 72.0, 16.0, &stop.label, 10.5, theme.foreground);
    }
}

/// Interactive subway stepper: click any station to select its index.
pub fn subway_stepper_view(
    id: impl Into<String>,
    width: f32,
    height: f32,
    stops: Vec<SubwayStop>,
    theme: ThemeTokens,
    mut on_select: impl FnMut(usize) + 'static,
) -> impl View {
    let count = stops.len();
    interactive_canvas_view(
        id,
        width.max(180.0),
        height.max(72.0),
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_subway_stepper(&mut ctx, &stops, &theme);
        },
        move |ev| {
            if let CanvasPointerEvent::Down { x, rect, .. } = ev {
                if count == 0 {
                    return;
                }
                let pad_x = 38.0_f32.min(rect.width * 0.12);
                let usable_w = (rect.width - pad_x * 2.0).max(1.0);
                let frac = ((x - pad_x) / usable_w).clamp(0.0, 1.0);
                let idx = (frac * (count.saturating_sub(1)) as f32).round() as usize;
                on_select(idx.min(count - 1));
            }
        },
    )
}
