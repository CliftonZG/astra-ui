//! Modular synth patchbay cable matrix and interactive cubic-bezier easing curve editor.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;

/// A single patch cord connecting output jack `out_idx` to input jack `in_idx`.
#[derive(Debug, Clone, Copy)]
pub struct PatchCable {
    pub out_idx: usize,
    pub in_idx: usize,
    pub color: Color,
}

/// Visual configuration for a Eurorack-style modular patchbay.
#[derive(Debug, Clone)]
pub struct PatchbaySpec {
    pub outputs: Vec<String>,
    pub inputs: Vec<String>,
    pub cables: Vec<PatchCable>,
    /// Currently armed output jack awaiting an input click.
    pub armed_out: Option<usize>,
}

impl Default for PatchbaySpec {
    fn default() -> Self {
        Self {
            outputs: vec!["VCO".into(), "LFO".into(), "ENV".into(), "NOISE".into()],
            inputs: vec!["VCF".into(), "VCA".into(), "PITCH".into(), "PWM".into()],
            cables: vec![
                PatchCable { out_idx: 0, in_idx: 0, color: Color::rgba(0.98, 0.42, 0.22, 1.0) },
                PatchCable { out_idx: 1, in_idx: 3, color: Color::rgba(0.24, 0.84, 0.96, 1.0) },
                PatchCable { out_idx: 2, in_idx: 1, color: Color::rgba(0.96, 0.80, 0.20, 1.0) },
            ],
            armed_out: None,
        }
    }
}

fn jack_pos(rect_w: f32, count: usize, idx: usize, y: f32) -> (f32, f32) {
    let n = count.max(1) as f32;
    let pad = 28.0;
    let span = (rect_w - pad * 2.0).max(20.0);
    let x = if count <= 1 {
        rect_w * 0.5
    } else {
        pad + (idx as f32 / (n - 1.0)) * span
    };
    (x, y)
}

/// Paints a modular synth patchbay with 3.5mm jacks and catenary gravity-sagging patch cords.
pub fn paint_patchbay(ctx: &mut DrawCtx<'_>, spec: &PatchbaySpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.09, 0.10, 0.12, 1.0), 10.0);

    let out_y = 38.0;
    let in_y = (rect.height - 38.0).max(out_y + 40.0);
    ctx.text(10.0, 4.0, rect.width - 20.0, 13.0, "MODULAR PATCHBAY  (CLICK OUT -> IN)", 9.0, Color::rgba(0.75, 0.79, 0.85, 0.9));

    // Draw output and input 3.5mm jacks.
    for (i, lbl) in spec.outputs.iter().enumerate() {
        let (jx, jy) = jack_pos(rect.width, spec.outputs.len(), i, out_y);
        let armed = spec.armed_out == Some(i);
        ctx.circle(jx, jy, 11.0, if armed { Color::rgba(0.98, 0.78, 0.22, 1.0) } else { Color::rgba(0.58, 0.62, 0.68, 1.0) });
        ctx.circle(jx, jy, 5.5, Color::rgba(0.05, 0.06, 0.07, 1.0));
        ctx.text_center(jx - 26.0, jy - 22.0, 52.0, 12.0, lbl, 8.5, Color::rgba(0.92, 0.95, 0.98, 0.95));
    }
    for (i, lbl) in spec.inputs.iter().enumerate() {
        let (jx, jy) = jack_pos(rect.width, spec.inputs.len(), i, in_y);
        ctx.circle(jx, jy, 11.0, Color::rgba(0.42, 0.46, 0.52, 1.0));
        ctx.circle(jx, jy, 5.5, Color::rgba(0.05, 0.06, 0.07, 1.0));
        ctx.text_center(jx - 26.0, jy + 13.0, 52.0, 12.0, lbl, 8.5, Color::rgba(0.88, 0.91, 0.96, 0.94));
    }

    // Draw quadratic gravity-sagging patch cords on top of the jacks.
    for cable in &spec.cables {
        if cable.out_idx >= spec.outputs.len() || cable.in_idx >= spec.inputs.len() {
            continue;
        }
        let p0 = jack_pos(rect.width, spec.outputs.len(), cable.out_idx, out_y);
        let p2 = jack_pos(rect.width, spec.inputs.len(), cable.in_idx, in_y);
        let sag = 26.0 + (p0.0 - p2.0).abs() * 0.12;
        let p1 = ((p0.0 + p2.0) * 0.5, (p0.1 + p2.1) * 0.5 + sag);

        let steps = 20usize;
        let mut pts = Vec::with_capacity(steps + 1);
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let mt = 1.0 - t;
            let x = mt * mt * p0.0 + 2.0 * mt * t * p1.0 + t * t * p2.0;
            let y = mt * mt * p0.1 + 2.0 * mt * t * p1.1 + t * t * p2.1;
            pts.push((x, y));
        }
        ctx.polyline(&pts, 5.5, Color::rgba(0.0, 0.0, 0.0, 0.42));
        ctx.polyline(&pts, 3.2, cable.color);
        ctx.circle(p0.0, p0.1, 4.5, cable.color);
        ctx.circle(p2.0, p2.1, 4.5, cable.color);
    }
}

/// Interactive patchbay: click an output jack (top) to arm, then click an input jack (bottom) to toggle a cable.
pub fn patchbay_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: PatchbaySpec,
    mut on_jack_click: impl FnMut(bool, usize) + 'static,
) -> impl View {
    let out_n = spec.outputs.len().max(1);
    let in_n = spec.inputs.len().max(1);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_patchbay(&mut ctx, &paint_spec);
        },
        move |ev| {
            if let CanvasPointerEvent::Down { x, y, rect, .. } = ev {
                let is_out = y < rect.height * 0.5;
                let count = if is_out { out_n } else { in_n };
                let u = ((x - 28.0) / (rect.width - 56.0).max(1.0)).clamp(0.0, 1.0);
                let idx = (u * (count.saturating_sub(1)) as f32).round() as usize;
                on_jack_click(is_out, idx.min(count - 1));
            }
        },
    )
}

/// Visual configuration for an interactive cubic-bezier easing curve editor.
#[derive(Debug, Clone)]
pub struct BezierCurveSpec {
    pub p1: (f32, f32),
    pub p2: (f32, f32),
    /// Optional live preview time `0.0..=1.0`.
    pub preview_t: f32,
    pub accent: Color,
}

impl Default for BezierCurveSpec {
    fn default() -> Self {
        Self {
            p1: (0.22, 0.85),
            p2: (0.68, 0.12),
            preview_t: 0.45,
            accent: Color::rgba(0.36, 0.78, 1.0, 1.0),
        }
    }
}

fn eval_cubic(p1: (f32, f32), p2: (f32, f32), t: f32) -> (f32, f32) {
    let mt = 1.0 - t;
    let x = 3.0 * mt * mt * t * p1.0 + 3.0 * mt * t * t * p2.0 + t * t * t;
    let y = 3.0 * mt * mt * t * p1.1 + 3.0 * mt * t * t * p2.1 + t * t * t;
    (x, y)
}

/// Paints a cubic-bezier easing graph with tangent handles, grid, and live preview dot.
pub fn paint_bezier_editor(ctx: &mut DrawCtx<'_>, spec: &BezierCurveSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.07, 0.08, 0.10, 1.0), 10.0);

    let pad = 22.0;
    let w = (rect.width - pad * 2.0).max(40.0);
    let h = (rect.height - pad * 2.0 - 12.0).max(40.0);
    let map = |(u, v): (f32, f32)| (pad + u * w, pad + (1.0 - v) * h);

    // 4x4 grid + linear reference diagonal.
    for i in 0..=4 {
        let f = i as f32 / 4.0;
        let gx = pad + f * w;
        let gy = pad + f * h;
        ctx.hairline(gx, pad, gx, pad + h, Color::rgba(1.0, 1.0, 1.0, 0.07));
        ctx.hairline(pad, gy, pad + w, gy, Color::rgba(1.0, 1.0, 1.0, 0.07));
    }
    let s0 = map((0.0, 0.0));
    let s3 = map((1.0, 1.0));
    let s1 = map(spec.p1);
    let s2 = map(spec.p2);
    ctx.hairline(s0.0, s0.1, s3.0, s3.1, Color::rgba(1.0, 1.0, 1.0, 0.14));

    // Tangent arms.
    ctx.line(s0.0, s0.1, s1.0, s1.1, 1.5, Color::rgba(0.98, 0.56, 0.24, 0.85));
    ctx.line(s3.0, s3.1, s2.0, s2.1, 1.5, Color::rgba(0.74, 0.48, 0.98, 0.85));

    // Sampled cubic-bezier curve.
    let steps = 36usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        pts.push(map(eval_cubic(spec.p1, spec.p2, i as f32 / steps as f32)));
    }
    ctx.polyline(&pts, 2.8, spec.accent);

    // Preview dot + control handles.
    let prev_pt = map(eval_cubic(spec.p1, spec.p2, spec.preview_t.clamp(0.0, 1.0)));
    ctx.circle(prev_pt.0, prev_pt.1, 4.5, Color::rgba(0.98, 0.96, 0.92, 1.0));
    ctx.circle(s1.0, s1.1, 6.5, Color::rgba(0.98, 0.56, 0.24, 1.0));
    ctx.circle(s2.0, s2.1, 6.5, Color::rgba(0.74, 0.48, 0.98, 1.0));

    let lbl = format!("bezier({:.2}, {:.2}, {:.2}, {:.2})", spec.p1.0, spec.p1.1, spec.p2.0, spec.p2.1);
    ctx.text_center(0.0, rect.height - 16.0, rect.width, 14.0, lbl, 9.0, Color::rgba(0.88, 0.91, 0.96, 0.95));
}

/// Interactive bezier curve editor: drag either tangent handle (`P1` or `P2`) to reshape the easing curve.
pub fn bezier_editor_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: BezierCurveSpec,
    mut on_change: impl FnMut((f32, f32), (f32, f32)) + 'static,
) -> impl View {
    let mut p1 = spec.p1;
    let mut p2 = spec.p2;
    let mut dragging_p1: Option<bool> = None;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_bezier_editor(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, y, rect, .. } => {
                let pad = 22.0;
                let w = (rect.width - pad * 2.0).max(40.0);
                let h = (rect.height - pad * 2.0 - 12.0).max(40.0);
                let u = ((x - pad) / w).clamp(0.0, 1.0);
                let v = (1.0 - (y - pad) / h).clamp(0.0, 1.0);
                let d1 = (u - p1.0).hypot(v - p1.1);
                let d2 = (u - p2.0).hypot(v - p2.1);
                let pick = d1 <= d2;
                dragging_p1 = Some(pick);
                if pick { p1 = (u, v); } else { p2 = (u, v); }
                on_change(p1, p2);
            }
            CanvasPointerEvent::Drag { x, y, rect, .. } => {
                if let Some(pick) = dragging_p1 {
                    let pad = 22.0;
                    let w = (rect.width - pad * 2.0).max(40.0);
                    let h = (rect.height - pad * 2.0 - 12.0).max(40.0);
                    let u = ((x - pad) / w).clamp(0.0, 1.0);
                    let v = (1.0 - (y - pad) / h).clamp(0.0, 1.0);
                    if pick { p1 = (u, v); } else { p2 = (u, v); }
                    on_change(p1, p2);
                }
            }
            CanvasPointerEvent::Up { .. } => dragging_p1 = None,
            _ => {}
        },
    )
}
