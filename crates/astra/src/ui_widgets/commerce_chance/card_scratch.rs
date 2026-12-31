//! Physical payment card preview (front/back flip) and interactive scratch-off metallic foil card.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Visual configuration for a physical EMV credit / debit card preview.
#[derive(Debug, Clone)]
pub struct PaymentCardSpec {
    pub brand: String,
    pub number: String,
    pub holder: String,
    pub expiry: String,
    pub cvv: String,
    pub show_back: bool,
}

impl Default for PaymentCardSpec {
    fn default() -> Self {
        Self {
            brand: "ASTRA METAL".into(),
            number: "4532  8910  4402  7781".into(),
            holder: "ALEX TAN".into(),
            expiry: "09/29".into(),
            cvv: "842".into(),
            show_back: false,
        }
    }
}

/// Paints a sleek metallic payment card with EMV chip, contactless waves, or magstripe/CVV back.
pub fn paint_payment_card(ctx: &mut DrawCtx<'_>, spec: &PaymentCardSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.05, 0.06, 0.08, 1.0), 10.0);

    let pad = 8.0;
    let w = (rect.width - pad * 2.0).max(160.0);
    let h = (rect.height - pad * 2.0).max(100.0);

    // Metallic titanium card body + subtle diagonal sheen band.
    ctx.rounded_rect(pad, pad, w, h, 12.0, Color::rgba(0.14, 0.17, 0.24, 1.0));
    ctx.rounded_rect(pad, pad + h * 0.55, w, h * 0.45, 10.0, Color::rgba(0.10, 0.13, 0.19, 1.0));

    if spec.show_back {
        // Magnetic stripe + signature strip + CVV box.
        ctx.rounded_rect(pad, pad + 18.0, w, 28.0, 0.0, Color::rgba(0.04, 0.05, 0.06, 1.0));
        ctx.rounded_rect(pad + 16.0, pad + 58.0, w - 84.0, 24.0, 3.0, Color::rgba(0.88, 0.87, 0.84, 1.0));
        ctx.rounded_rect(pad + w - 62.0, pad + 58.0, 46.0, 24.0, 3.0, Color::rgba(0.96, 0.96, 0.98, 1.0));
        ctx.text_center(pad + w - 62.0, pad + 62.0, 46.0, 16.0, &spec.cvv, 11.5, Color::rgba(0.10, 0.12, 0.16, 1.0));
        ctx.text(pad + 16.0, pad + h - 22.0, w - 32.0, 14.0, "CLICK CARD TO FLIP FRONT", 8.5, Color::rgba(0.70, 0.75, 0.84, 0.9));
        return;
    }

    // Top brand + contactless icon arcs.
    ctx.text(pad + 16.0, pad + 12.0, w * 0.6, 16.0, &spec.brand, 11.0, Color::rgba(0.95, 0.96, 0.98, 0.95));
    for r in [6.0_f32, 10.0, 14.0] {
        let mut pts = Vec::with_capacity(9);
        for i in 0..=8 {
            let a = -PI * 0.28 + (i as f32 / 8.0) * (PI * 0.56);
            pts.push((pad + w - 26.0 + a.cos() * r, pad + 22.0 + a.sin() * r));
        }
        ctx.polyline(&pts, 1.5, Color::rgba(0.72, 0.80, 0.92, 0.75));
    }

    // Metallic gold EMV chip.
    ctx.rounded_rect(pad + 18.0, pad + 38.0, 34.0, 26.0, 4.0, Color::rgba(0.86, 0.72, 0.34, 1.0));
    ctx.hairline(pad + 18.0, pad + 51.0, pad + 52.0, pad + 51.0, Color::rgba(0.42, 0.34, 0.14, 0.65));
    ctx.hairline(pad + 35.0, pad + 38.0, pad + 35.0, pad + 64.0, Color::rgba(0.42, 0.34, 0.14, 0.65));

    // Embossed card number + holder & expiry.
    ctx.text(pad + 18.0, pad + 78.0, w - 36.0, 20.0, &spec.number, 13.5, Color::rgba(0.96, 0.97, 0.99, 1.0));
    ctx.text(pad + 18.0, pad + h - 24.0, w * 0.6, 15.0, &spec.holder, 9.5, Color::rgba(0.80, 0.85, 0.92, 0.92));
    ctx.text_right(pad + w - 74.0, pad + h - 24.0, 56.0, 15.0, &spec.expiry, 9.5, Color::rgba(0.92, 0.95, 0.99, 0.95));
}

/// Interactive payment card: click to flip between front (EMV chip) and back (CVV).
pub fn payment_card_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: PaymentCardSpec,
    mut on_flip: impl FnMut() + 'static,
) -> impl View {
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_payment_card(&mut ctx, &paint_spec);
        },
        move |ev| {
            if matches!(ev, CanvasPointerEvent::Down { .. }) {
                on_flip();
            }
        },
    )
}

/// Visual configuration for an interactive scratch-off metallic foil card.
#[derive(Debug, Clone)]
pub struct ScratchCardSpec {
    pub reward_code: String,
    pub cols: usize,
    pub rows: usize,
    /// `true` = foil cell scratched off revealing the reward underneath.
    pub scratched: Vec<bool>,
}

impl Default for ScratchCardSpec {
    fn default() -> Self {
        let cols = 12;
        let rows = 5;
        let mut scratched = vec![false; cols * rows];
        // Pre-scratch a small diagonal preview strip so the metaphor is immediately obvious.
        for &(r, c) in &[(1, 3), (2, 4), (2, 5), (3, 6)] {
            scratched[r * cols + c] = true;
        }
        Self {
            reward_code: "WIN  •  ASTRA-50%".into(),
            cols,
            rows,
            scratched,
        }
    }
}

/// Paints a golden reward card overlaid by a pointer-erasable metallic silver foil grid.
pub fn paint_scratch_card(ctx: &mut DrawCtx<'_>, spec: &ScratchCardSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.07, 0.08, 0.10, 1.0), 10.0);

    let pad = 12.0;
    let w = (rect.width - pad * 2.0).max(120.0);
    let h = (rect.height - pad * 2.0 - 16.0).max(60.0);

    // Golden reward layer underneath.
    ctx.rounded_rect(pad, pad, w, h, 8.0, Color::rgba(0.96, 0.78, 0.22, 1.0));
    ctx.text_center(pad, pad + h * 0.34, w, 24.0, &spec.reward_code, 16.0, Color::rgba(0.14, 0.10, 0.04, 1.0));

    // Metallic silver foil overlay cells (unscratched cells cover the reward).
    let cols = spec.cols.max(1);
    let rows = spec.rows.max(1);
    let cw = w / cols as f32;
    let rh = h / rows as f32;
    for r in 0..rows {
        for c in 0..cols {
            let cleared = spec.scratched.get(r * cols + c).copied().unwrap_or(false);
            if !cleared {
                let shade = if (r + c) % 2 == 0 { 0.68 } else { 0.63 };
                ctx.rounded_rect(pad + c as f32 * cw, pad + r as f32 * rh, cw + 0.5, rh + 0.5, 1.0, Color::rgba(shade, shade + 0.02, shade + 0.05, 1.0));
            }
        }
    }

    let pct = if spec.scratched.is_empty() {
        0.0
    } else {
        spec.scratched.iter().filter(|&&b| b).count() as f32 / spec.scratched.len() as f32 * 100.0
    };
    ctx.text_center(0.0, rect.height - 16.0, rect.width, 13.0, format!("DRAG TO SCRATCH FOIL  ({pct:.0}%)"), 9.0, Color::rgba(0.84, 0.88, 0.94, 0.92));
}

/// Interactive scratch-off card: click & drag across the metallic foil to erase cells.
pub fn scratch_card_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: ScratchCardSpec,
    mut on_scratch: impl FnMut(usize) + 'static,
) -> impl View {
    let cols = spec.cols.max(1);
    let rows = spec.rows.max(1);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_scratch_card(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, y, rect, .. }
            | CanvasPointerEvent::Drag { x, y, rect, .. } => {
                let pad = 12.0;
                let w = (rect.width - pad * 2.0).max(1.0);
                let h = (rect.height - pad * 2.0 - 16.0).max(1.0);
                if x >= pad && y >= pad && x <= pad + w && y <= pad + h {
                    let c = (((x - pad) / w) * cols as f32).floor().clamp(0.0, (cols - 1) as f32) as usize;
                    let r = (((y - pad) / h) * rows as f32).floor().clamp(0.0, (rows - 1) as f32) as usize;
                    on_scratch(r * cols + c);
                }
            }
            _ => {}
        },
    )
}
