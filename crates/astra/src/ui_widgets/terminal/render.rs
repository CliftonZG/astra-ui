//! GPU canvas renderer for Terminal Emulator & tmux Split-Pane Multiplexer.

use super::model::{PaneNode, SplitDir, TermBuffer, TermMultiplexer, TERM_DEFAULT_BG};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};

/// Monospace character cell dimensions in logical pixels.
pub const CELL_W: f32 = 8.4;
pub const CELL_H: f32 = 17.0;
const PANE_BAR_H: f32 = 22.0;

/// Paints a single [`TermBuffer`] inside the local sub-rect `bounds`.
pub fn paint_terminal_buffer(
    ctx: &mut DrawCtx<'_>,
    buf: &TermBuffer,
    bounds: Rect,
    focused: bool,
    theme: &ThemeTokens,
) {
    let (ox, oy, w, h) = (bounds.x, bounds.y, bounds.width, bounds.height);
    ctx.rounded_rect(ox, oy, w, h, 6.0, TERM_DEFAULT_BG);

    let pad_x = 8.0;
    let pad_y = 6.0;
    let max_rows = (((h - pad_y * 2.0) / CELL_H).floor() as usize).min(buf.rows);
    let q_len = buf.search_query.chars().count();

    for r in 0..max_rows {
        let Some(row) = buf.screen.get(r) else { continue };
        let ry = oy + pad_y + r as f32 * CELL_H;

        // Paint per-cell non-default backgrounds & search highlights.
        for (c, cell) in row.iter().enumerate() {
            let cx = ox + pad_x + c as f32 * CELL_W;
            if cx + CELL_W > ox + w - 6.0 {
                break;
            }
            let bg = if cell.attr.inverse { cell.fg } else { cell.bg };
            if bg != TERM_DEFAULT_BG {
                ctx.rounded_rect(cx, ry, CELL_W, CELL_H, 0.0, bg);
            }
        }

        // Paint search hit highlights on this row.
        if q_len > 0 {
            for &(hr, hc) in &buf.search_hits {
                if hr == r {
                    let hx = ox + pad_x + hc as f32 * CELL_W;
                    let hw = (q_len as f32 * CELL_W).min((ox + w - 6.0 - hx).max(0.0));
                    if hw > 0.0 {
                        ctx.rounded_rect(hx, ry, hw, CELL_H - 1.0, 2.0, Color::rgba(0.98, 0.78, 0.18, 0.38));
                    }
                }
            }
        }

        // Batch contiguous cells with identical foreground color into a single text run.
        let mut c = 0;
        while c < row.len() {
            if row[c].ch == ' ' {
                c += 1;
                continue;
            }
            let fg = if row[c].attr.inverse { row[c].bg } else { row[c].fg };
            let start = c;
            let mut run = String::new();
            while c < row.len() {
                let cell_fg = if row[c].attr.inverse { row[c].bg } else { row[c].fg };
                if cell_fg != fg && row[c].ch != ' ' {
                    break;
                }
                run.push(row[c].ch);
                c += 1;
            }
            let trimmed = run.trim_end();
            if !trimmed.is_empty() {
                let rx = ox + pad_x + start as f32 * CELL_W;
                let rw = (ox + w - 8.0 - rx).max(0.0);
                if rw > 0.0 {
                    ctx.text(rx, ry + 1.0, rw, CELL_H, trimmed, 12.0, fg);
                }
            }
        }
    }

    // Active cursor block.
    if focused && buf.cursor_row < max_rows {
        let cur_x = ox + pad_x + buf.cursor_col as f32 * CELL_W;
        let cur_y = oy + pad_y + buf.cursor_row as f32 * CELL_H;
        if cur_x + CELL_W <= ox + w - 4.0 {
            ctx.rounded_rect(cur_x, cur_y + 1.0, CELL_W, CELL_H - 2.0, 1.5, theme.accent);
        }
    }
}

/// Recursively paints a tmux-style [`TermMultiplexer`] split-pane tree.
pub fn paint_mux_layout(ctx: &mut DrawCtx<'_>, mux: &TermMultiplexer, theme: &ThemeTokens) {
    ctx.clear(Color::rgba(0.04, 0.05, 0.07, 1.0), 8.0);
    paint_node(
        ctx,
        &mux.root,
        0.0,
        0.0,
        ctx.rect.width,
        ctx.rect.height,
        mux.active_pane,
        theme,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_node(
    ctx: &mut DrawCtx<'_>,
    node: &PaneNode,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    active_pane: u64,
    theme: &ThemeTokens,
) {
    match node {
        PaneNode::Leaf { pane_id, title, cwd, buffer } => {
            let focused = *pane_id == active_pane;
            let bar_bg = if focused {
                Color::rgba(0.16, 0.22, 0.34, 1.0)
            } else {
                Color::rgba(0.11, 0.12, 0.16, 1.0)
            };
            ctx.rounded_rect(x + 2.0, y + 2.0, (w - 4.0).max(0.0), PANE_BAR_H, 4.0, bar_bg);
            ctx.text(
                x + 10.0,
                y + 5.0,
                (w - 20.0).max(0.0),
                16.0,
                format!("#{pane_id} {title}  ({cwd})"),
                11.0,
                if focused { Color::WHITE } else { Color::rgba(0.68, 0.72, 0.80, 1.0) },
            );
            paint_terminal_buffer(
                ctx,
                buffer,
                Rect::new(
                    x + 2.0,
                    y + PANE_BAR_H + 4.0,
                    (w - 4.0).max(0.0),
                    (h - PANE_BAR_H - 6.0).max(0.0),
                ),
                focused,
                theme,
            );
        }
        PaneNode::Split { dir, ratio, first, second } => {
            let r = ratio.clamp(0.15, 0.85);
            match dir {
                SplitDir::Vertical => {
                    let w1 = w * r;
                    paint_node(ctx, first, x, y, w1, h, active_pane, theme);
                    paint_node(ctx, second, x + w1, y, w - w1, h, active_pane, theme);
                    ctx.line(x + w1, y, x + w1, y + h, 1.5, Color::rgba(0.28, 0.32, 0.42, 0.9));
                }
                SplitDir::Horizontal => {
                    let h1 = h * r;
                    paint_node(ctx, first, x, y, w, h1, active_pane, theme);
                    paint_node(ctx, second, x, y + h1, w, h - h1, active_pane, theme);
                    ctx.line(x, y + h1, x + w, y + h1, 1.5, Color::rgba(0.28, 0.32, 0.42, 0.9));
                }
            }
        }
    }
}

/// Maps local pointer coordinates `(x, y)` inside a single terminal pane rect to `(row, col)`.
#[must_use]
pub fn hit_test_terminal_cell(buf: &TermBuffer, x: f32, y: f32, _rect: Rect) -> Option<(usize, usize)> {
    let lx = x - 8.0;
    let ly = y - 6.0;
    if lx < 0.0 || ly < 0.0 {
        return None;
    }
    let col = (lx / CELL_W).floor() as usize;
    let row = (ly / CELL_H).floor() as usize;
    if row < buf.rows && col < buf.cols {
        Some((row, col))
    } else {
        None
    }
}
