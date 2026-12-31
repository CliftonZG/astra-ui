//! Cover-Flow / Rolodex perspective card strip and draggable corkboard sticky notes.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;

/// A single item in a Cover-Flow / Rolodex perspective strip.
#[derive(Debug, Clone)]
pub struct CoverFlowItem {
    pub title: String,
    pub subtitle: String,
    pub color: Color,
}

/// Visual configuration for a Cover-Flow / Rolodex strip.
#[derive(Debug, Clone)]
pub struct CoverFlowSpec {
    pub items: Vec<CoverFlowItem>,
    pub selected: usize,
}

impl Default for CoverFlowSpec {
    fn default() -> Self {
        Self {
            items: vec![
                CoverFlowItem { title: "SYNTHWAVE 84".into(), subtitle: "Tape 01".into(), color: Color::rgba(0.86, 0.28, 0.48, 1.0) },
                CoverFlowItem { title: "KYOTO DRIFT".into(), subtitle: "Tape 02".into(), color: Color::rgba(0.24, 0.64, 0.92, 1.0) },
                CoverFlowItem { title: "ASTRA LIVE".into(), subtitle: "Tape 03".into(), color: Color::rgba(0.95, 0.62, 0.20, 1.0) },
                CoverFlowItem { title: "NIGHT TRAIN".into(), subtitle: "Tape 04".into(), color: Color::rgba(0.30, 0.80, 0.56, 1.0) },
                CoverFlowItem { title: "SOLARIS".into(), subtitle: "Tape 05".into(), color: Color::rgba(0.66, 0.44, 0.94, 1.0) },
            ],
            selected: 2,
        }
    }
}

/// Paints a fanned Cover-Flow / Rolodex strip with back-to-front depth layering and center pop.
pub fn paint_cover_flow(ctx: &mut DrawCtx<'_>, spec: &CoverFlowSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 10.0);
    if spec.items.is_empty() {
        return;
    }

    let sel = spec.selected.min(spec.items.len() - 1);
    let cx = rect.width * 0.5;
    let cy = rect.height * 0.48;
    let base_w = (rect.width * 0.30).clamp(84.0, 136.0);
    let base_h = (rect.height * 0.68).clamp(76.0, 136.0);

    // Paint flanking cards from farthest to nearest so center card sits cleanly on top.
    for dist in (1..=2_isize).rev() {
        for side in [-1_isize, 1_isize] {
            let idx = sel as isize + side * dist;
            if idx < 0 || idx >= spec.items.len() as isize {
                continue;
            }
            let item = &spec.items[idx as usize];
            let scale = if dist == 1 { 0.82 } else { 0.66 };
            let cw = base_w * scale * 0.82;
            let ch = base_h * scale;
            let x = cx + (side as f32) * (base_w * 0.58 + (dist - 1) as f32 * 44.0) - cw * 0.5;
            let y = cy - ch * 0.5;
            let dim = if dist == 1 { 0.68 } else { 0.40 };
            ctx.rounded_rect(x + 3.0, y + 4.0, cw, ch, 8.0, Color::rgba(0.0, 0.0, 0.0, 0.45));
            ctx.rounded_rect(x, y, cw, ch, 8.0, Color::rgba(item.color.r * dim, item.color.g * dim, item.color.b * dim, 1.0));
        }
    }

    // Center active card.
    let active = &spec.items[sel];
    let x = cx - base_w * 0.5;
    let y = cy - base_h * 0.5;
    ctx.rounded_rect(x + 4.0, y + 6.0, base_w, base_h, 10.0, Color::rgba(0.0, 0.0, 0.0, 0.55));
    ctx.rounded_rect(x, y, base_w, base_h, 10.0, active.color);
    ctx.rounded_rect(x + 8.0, y + 10.0, base_w - 16.0, base_h * 0.46, 6.0, Color::rgba(0.08, 0.09, 0.12, 0.34));
    ctx.text_center(x + 6.0, y + base_h * 0.62, base_w - 12.0, 16.0, &active.title, 10.5, Color::rgba(0.10, 0.09, 0.08, 0.96));
    ctx.text_center(x + 6.0, y + base_h * 0.78, base_w - 12.0, 14.0, &active.subtitle, 9.0, Color::rgba(0.14, 0.13, 0.12, 0.85));

    let foot = format!("{} / {}", sel + 1, spec.items.len());
    ctx.text_center(0.0, rect.height - 16.0, rect.width, 13.0, foot, 9.5, Color::rgba(0.84, 0.87, 0.92, 0.95));
}

/// Interactive Cover-Flow strip: click left/right side or scroll wheel to flip cards.
pub fn cover_flow_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: CoverFlowSpec,
    mut on_select: impl FnMut(usize) + 'static,
) -> impl View {
    let count = spec.items.len().max(1);
    let mut sel = spec.selected.min(count - 1);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_cover_flow(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, rect, .. } => {
                sel = if x < rect.width * 0.5 {
                    sel.saturating_sub(1)
                } else {
                    (sel + 1).min(count - 1)
                };
                on_select(sel);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                sel = if dy < 0.0 {
                    (sel + 1).min(count - 1)
                } else {
                    sel.saturating_sub(1)
                };
                on_select(sel);
            }
            _ => {}
        },
    )
}

/// A single pinned sticky note on a corkboard.
#[derive(Debug, Clone)]
pub struct StickyNote {
    pub title: String,
    pub body: String,
    /// Normalized `(x, y)` center position in `0.0..=1.0`.
    pub pos: (f32, f32),
    pub color: Color,
}

/// Visual configuration for a draggable corkboard sticky-note cluster.
#[derive(Debug, Clone)]
pub struct CorkboardSpec {
    pub notes: Vec<StickyNote>,
}

impl Default for CorkboardSpec {
    fn default() -> Self {
        Self {
            notes: vec![
                StickyNote { title: "SHIP v1".into(), body: "Audit demos".into(), pos: (0.24, 0.36), color: Color::rgba(0.99, 0.91, 0.48, 1.0) },
                StickyNote { title: "AUDIO".into(), body: "Check VU".into(), pos: (0.56, 0.58), color: Color::rgba(0.62, 0.94, 0.78, 1.0) },
                StickyNote { title: "IDEA".into(), body: "Add shader".into(), pos: (0.78, 0.32), color: Color::rgba(0.99, 0.72, 0.72, 1.0) },
            ],
        }
    }
}

/// Paints a framed corkboard with pushpinned pastel sticky notes and soft paper drop shadows.
pub fn paint_corkboard_notes(ctx: &mut DrawCtx<'_>, spec: &CorkboardSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.24, 0.17, 0.11, 1.0), 10.0);
    ctx.rounded_rect(6.0, 6.0, rect.width - 12.0, rect.height - 12.0, 6.0, Color::rgba(0.42, 0.30, 0.19, 1.0));

    let note_w = 92.0;
    let note_h = 74.0;
    for note in &spec.notes {
        let nx = (note.pos.0.clamp(0.14, 0.86) * rect.width - note_w * 0.5).clamp(10.0, (rect.width - note_w - 10.0).max(10.0));
        let ny = (note.pos.1.clamp(0.18, 0.82) * rect.height - note_h * 0.5).clamp(10.0, (rect.height - note_h - 10.0).max(10.0));
        // Drop shadow + sticky paper + top adhesive band + red pushpin.
        ctx.rounded_rect(nx + 4.0, ny + 5.0, note_w, note_h, 3.0, Color::rgba(0.0, 0.0, 0.0, 0.32));
        ctx.rounded_rect(nx, ny, note_w, note_h, 3.0, note.color);
        ctx.rounded_rect(nx, ny, note_w, 14.0, 2.0, Color::rgba(0.0, 0.0, 0.0, 0.07));
        ctx.circle(nx + note_w * 0.5, ny + 6.0, 4.5, Color::rgba(0.88, 0.20, 0.22, 1.0));
        ctx.circle(nx + note_w * 0.5 - 1.2, ny + 4.8, 1.4, Color::rgba(1.0, 0.82, 0.82, 0.75));
        ctx.text(nx + 6.0, ny + 18.0, note_w - 12.0, 16.0, &note.title, 10.0, Color::rgba(0.14, 0.12, 0.10, 1.0));
        ctx.text(nx + 6.0, ny + 38.0, note_w - 12.0, 24.0, &note.body, 9.0, Color::rgba(0.24, 0.20, 0.18, 0.90));
    }
}

/// Interactive corkboard: click and drag any sticky note to reposition it.
pub fn corkboard_notes_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: CorkboardSpec,
    mut on_move: impl FnMut(usize, (f32, f32)) + 'static,
) -> impl View {
    let positions: Vec<(f32, f32)> = spec.notes.iter().map(|n| n.pos).collect();
    let mut active_idx: Option<usize> = None;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_corkboard_notes(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, y, rect, .. } => {
                let u = (x / rect.width.max(1.0)).clamp(0.14, 0.86);
                let v = (y / rect.height.max(1.0)).clamp(0.18, 0.82);
                let mut best = None;
                let mut best_d = f32::MAX;
                for (i, &(px, py)) in positions.iter().enumerate() {
                    let d = (u - px).hypot(v - py);
                    if d < best_d {
                        best_d = d;
                        best = Some(i);
                    }
                }
                if let Some(i) = best {
                    active_idx = Some(i);
                    on_move(i, (u, v));
                }
            }
            CanvasPointerEvent::Drag { x, y, rect, .. } => {
                if let Some(i) = active_idx {
                    let u = (x / rect.width.max(1.0)).clamp(0.14, 0.86);
                    let v = (y / rect.height.max(1.0)).clamp(0.18, 0.82);
                    on_move(i, (u, v));
                }
            }
            CanvasPointerEvent::Up { .. } => active_idx = None,
            _ => {}
        },
    )
}
