//! Boarding pass / perforated receipt ticket card and two-page editorial book spread.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;

/// Visual configuration for a boarding pass / perforated ticket card.
#[derive(Debug, Clone)]
pub struct BoardingPassSpec {
    pub origin: String,
    pub destination: String,
    pub flight: String,
    pub gate: String,
    pub seat: String,
    pub accent: Color,
}

impl Default for BoardingPassSpec {
    fn default() -> Self {
        Self {
            origin: "SIN".into(),
            destination: "NRT".into(),
            flight: "SQ 638".into(),
            gate: "B14".into(),
            seat: "12A".into(),
            accent: Color::rgba(0.16, 0.42, 0.86, 1.0),
        }
    }
}

/// Paints a perforated boarding pass card with semicircular side notches and barcode tear-off stub.
pub fn paint_boarding_pass(ctx: &mut DrawCtx<'_>, spec: &BoardingPassSpec) {
    let rect = ctx.rect;
    let bg = Color::rgba(0.05, 0.06, 0.08, 1.0);
    ctx.clear(bg, 10.0);

    let pad = 10.0;
    let w = (rect.width - pad * 2.0).max(160.0);
    let h = (rect.height - pad * 2.0).max(96.0);
    let perf_x = pad + w * 0.70;

    // Cream ticket card + colored header band.
    ctx.rounded_rect(pad, pad, w, h, 10.0, Color::rgba(0.95, 0.94, 0.90, 1.0));
    ctx.rounded_rect(pad, pad, w, 24.0, 8.0, spec.accent);
    ctx.text(pad + 12.0, pad + 4.0, w * 0.6, 16.0, format!("BOARDING PASS  •  {}", spec.flight), 10.0, Color::rgba(1.0, 1.0, 1.0, 0.96));

    // Main route & seat metadata.
    let dark = Color::rgba(0.10, 0.12, 0.16, 1.0);
    let muted = Color::rgba(0.28, 0.31, 0.36, 1.0);
    ctx.text(pad + 12.0, pad + 32.0, 68.0, 26.0, &spec.origin, 22.0, dark);
    ctx.text(pad + 80.0, pad + 36.0, 28.0, 20.0, "->", 14.0, spec.accent);
    ctx.text(pad + 110.0, pad + 32.0, 68.0, 26.0, &spec.destination, 22.0, dark);
    ctx.text(pad + 12.0, pad + 66.0, 72.0, 14.0, format!("GATE {}", spec.gate), 10.5, muted);
    ctx.text(pad + 96.0, pad + 66.0, 72.0, 14.0, format!("SEAT {}", spec.seat), 10.5, dark);

    // Dashed tear-off perforation line + semicircular side punch notches.
    let mut dy = pad + 8.0;
    while dy < pad + h - 8.0 {
        ctx.line(perf_x, dy, perf_x, (dy + 5.0).min(pad + h - 6.0), 1.4, Color::rgba(0.45, 0.46, 0.48, 0.55));
        dy += 10.0;
    }
    ctx.circle(perf_x, pad, 8.0, bg);
    ctx.circle(perf_x, pad + h, 8.0, bg);

    // Vertical barcode bars on the tear-off stub.
    let stub_x = perf_x + 14.0;
    let stub_w = (pad + w - stub_x - 10.0).max(24.0);
    let pattern = [2.0_f32, 1.0, 3.0, 1.5, 2.0, 1.0, 2.5, 1.5, 3.0, 1.0, 2.0];
    let mut bx = stub_x;
    for (i, &bw) in pattern.iter().enumerate() {
        if bx + bw > stub_x + stub_w {
            break;
        }
        if i % 2 == 0 {
            ctx.rounded_rect(bx, pad + 34.0, bw, h - 50.0, 0.5, dark);
        }
        bx += bw + 2.5;
    }
    ctx.text(stub_x, pad + h - 16.0, stub_w, 12.0, &spec.seat, 9.0, muted);
}

/// Visual configuration for a two-page editorial book spread with interactive page-peel corner.
#[derive(Debug, Clone)]
pub struct BookSpreadSpec {
    pub chapter: String,
    pub page: usize,
    pub total_pages: usize,
}

impl Default for BookSpreadSpec {
    fn default() -> Self {
        Self {
            chapter: "CHAPTER IV — DESIGN".into(),
            page: 12,
            total_pages: 48,
        }
    }
}

/// Paints an open two-page book spread with center spine gutter shadow and bottom-right corner peel cue.
pub fn paint_book_spread(ctx: &mut DrawCtx<'_>, spec: &BookSpreadSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.08, 0.10, 1.0), 10.0);

    let pad = 12.0;
    let w = (rect.width - pad * 2.0).max(120.0);
    let h = (rect.height - pad * 2.0).max(90.0);
    let mid_x = pad + w * 0.5;

    // Hardcover binding + cream paper pages + center gutter shadow.
    ctx.rounded_rect(pad - 3.0, pad - 2.0, w + 6.0, h + 4.0, 6.0, Color::rgba(0.26, 0.18, 0.14, 1.0));
    ctx.rounded_rect(pad, pad, w, h, 4.0, Color::rgba(0.96, 0.94, 0.89, 1.0));
    ctx.rounded_rect(mid_x - 8.0, pad, 16.0, h, 0.0, Color::rgba(0.0, 0.0, 0.0, 0.10));
    ctx.hairline(mid_x, pad, mid_x, pad + h, Color::rgba(0.25, 0.22, 0.18, 0.45));

    // Left page header + simulated editorial text lines.
    let ink = Color::rgba(0.12, 0.11, 0.10, 0.96);
    let rule = Color::rgba(0.28, 0.26, 0.24, 0.26);
    ctx.text(pad + 10.0, pad + 8.0, w * 0.5 - 20.0, 14.0, &spec.chapter, 8.5, ink);
    for side in 0..2 {
        let px = if side == 0 { pad + 12.0 } else { mid_x + 12.0 };
        let pw = (w * 0.5 - 26.0).max(20.0);
        for line_i in 0..6 {
            let ly = pad + 30.0 + line_i as f32 * 14.0;
            if ly > pad + h - 24.0 {
                break;
            }
            let lw = if line_i == 5 { pw * 0.65 } else { pw };
            ctx.rounded_rect(px, ly, lw, 4.0, 1.5, rule);
        }
    }

    // Page numbers.
    let left_p = spec.page.max(1);
    let right_p = (left_p + 1).min(spec.total_pages.max(2));
    ctx.text(pad + 10.0, pad + h - 18.0, 36.0, 14.0, left_p.to_string(), 9.0, ink);
    ctx.text_right(pad + w - 58.0, pad + h - 18.0, 36.0, 14.0, right_p.to_string(), 9.0, ink);

    // Bottom-right folded page-peel corner cue.
    let corner = 20.0;
    let cx0 = pad + w - corner;
    let cy0 = pad + h - corner;
    ctx.rounded_rect(cx0, cy0, corner, corner, 2.0, Color::rgba(0.84, 0.81, 0.74, 1.0));
    ctx.line(cx0, pad + h, pad + w, cy0, 1.6, Color::rgba(0.42, 0.38, 0.32, 0.55));
}

/// Interactive book spread: click left page to turn back, right page/corner peel to turn forward, or scroll.
pub fn book_spread_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: BookSpreadSpec,
    mut on_page: impl FnMut(usize) + 'static,
) -> impl View {
    let total = spec.total_pages.max(2);
    let mut page = spec.page.clamp(1, total - 1);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_book_spread(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, rect, .. } => {
                page = if x < rect.width * 0.5 {
                    page.saturating_sub(2).max(1)
                } else {
                    (page + 2).min(total - 1)
                };
                on_page(page);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                page = if dy < 0.0 {
                    (page + 2).min(total - 1)
                } else {
                    page.saturating_sub(2).max(1)
                };
                on_page(page);
            }
            _ => {}
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::paper_editorial::{
        paint_corkboard_notes, paint_cover_flow, CorkboardSpec, CoverFlowSpec,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn paper_editorial_emit_geometry() {
        let mut dl = DisplayList::default();
        let rect = Rect { x: 0.0, y: 0.0, width: 320.0, height: 160.0 };
        let mut ctx = DrawCtx::new(rect, &mut dl, None);
        paint_cover_flow(&mut ctx, &CoverFlowSpec::default());
        paint_corkboard_notes(&mut ctx, &CorkboardSpec::default());
        paint_boarding_pass(&mut ctx, &BoardingPassSpec::default());
        paint_book_spread(&mut ctx, &BookSpreadSpec::default());
        assert!(dl.commands.len() >= 60);
    }
}
