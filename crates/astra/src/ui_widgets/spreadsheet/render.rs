//! Virtualized GPU canvas renderer & pointer hit-testing for [`SheetGrid`].
//!
//! Only draws cells intersecting the visible viewport, supporting frozen header
//! rows, conditional formatting fills, inline data bars, selection ranges, and
//! the active cell's bottom-right drag-fill handle.

use super::model::{CellCoord, CellValue, SheetGrid};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};

/// Width of the row-number gutter on the left edge of the grid.
pub const ROW_GUTTER_WIDTH: f32 = 46.0;
/// Height of the column-letter header strip (`A`, `B`, `C`, ...).
pub const COL_HEADER_HEIGHT: f32 = 26.0;

fn stroke_box(ctx: &mut DrawCtx<'_>, x: f32, y: f32, w: f32, h: f32, width: f32, color: Color) {
    ctx.line(x, y, x + w, y, width, color);
    ctx.line(x + w, y, x + w, y + h, width, color);
    ctx.line(x + w, y + h, x, y + h, width, color);
    ctx.line(x, y + h, x, y, width, color);
}

/// Paints the visible window of `grid` onto `ctx`.
pub fn paint_spreadsheet_grid(ctx: &mut DrawCtx<'_>, grid: &SheetGrid, theme: &ThemeTokens) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.08, 0.09, 0.12, 1.0), 8.0);

    // Header backgrounds.
    let header_bg = Color::rgba(0.13, 0.14, 0.19, 1.0);
    let line_col = Color::rgba(0.24, 0.26, 0.32, 0.75);
    ctx.rounded_rect(0.0, 0.0, w, COL_HEADER_HEIGHT, 0.0, header_bg);
    ctx.rounded_rect(0.0, 0.0, ROW_GUTTER_WIDTH, h, 0.0, header_bg);

    // Compute visible columns.
    let mut visible_cols: Vec<(usize, f32, f32)> = Vec::new();
    let mut x = ROW_GUTTER_WIDTH;
    let mut col = grid.scroll_col;
    while x < w && col < grid.total_cols {
        let cw = grid.col_width(col);
        visible_cols.push((col, x, cw));
        ctx.text(
            x + 6.0,
            5.0,
            cw - 10.0,
            COL_HEADER_HEIGHT - 6.0,
            CellCoord::col_label(col),
            12.0,
            theme.foreground,
        );
        ctx.line(x, 0.0, x, h, 1.0, line_col);
        x += cw;
        col += 1;
    }

    // Compute visible rows (frozen rows first, then scrolled rows).
    let mut visible_rows: Vec<(usize, f32, f32, bool)> = Vec::new();
    let mut y = COL_HEADER_HEIGHT;
    for r in 0..grid.frozen_rows.min(grid.total_rows) {
        let rh = grid.row_height(r);
        if y >= h {
            break;
        }
        visible_rows.push((r, y, rh, true));
        y += rh;
    }
    let freeze_line_y = if grid.frozen_rows > 0 { Some(y) } else { None };
    let mut row = grid.scroll_row.max(grid.frozen_rows);
    while y < h && row < grid.total_rows {
        let rh = grid.row_height(row);
        visible_rows.push((row, y, rh, false));
        y += rh;
        row += 1;
    }

    // Paint rows & cells.
    for &(r, ry, rh, is_frozen) in &visible_rows {
        ctx.text(
            6.0,
            ry + 5.0,
            ROW_GUTTER_WIDTH - 10.0,
            rh - 6.0,
            (r + 1).to_string(),
            11.0,
            Color::rgba(0.62, 0.66, 0.74, 1.0),
        );
        ctx.line(0.0, ry, w, ry, 1.0, line_col);

        for &(c, cx, cw) in &visible_cols {
            let coord = CellCoord::new(r, c);
            let rec = grid.cells.get(&coord);
            let (cond_fill, data_bar) = grid.conditional_visual(coord);

            if let Some(bg) = cond_fill.or_else(|| rec.and_then(|r| r.format.fill)) {
                ctx.rounded_rect(cx + 1.0, ry + 1.0, cw - 1.0, rh - 1.0, 0.0, bg);
            } else if is_frozen {
                ctx.rounded_rect(
                    cx + 1.0,
                    ry + 1.0,
                    cw - 1.0,
                    rh - 1.0,
                    0.0,
                    Color::rgba(0.14, 0.16, 0.22, 0.85),
                );
            }

            if let Some((frac, bar_col)) = data_bar {
                let bw = ((cw - 6.0) * frac).max(2.0);
                ctx.rounded_rect(cx + 3.0, ry + 4.0, bw, rh - 8.0, 3.0, bar_col);
            }

            if grid.selection.contains(coord) {
                ctx.rounded_rect(
                    cx + 1.0,
                    ry + 1.0,
                    cw - 1.0,
                    rh - 1.0,
                    0.0,
                    Color::rgba(0.24, 0.56, 0.96, 0.20),
                );
            }

            if let Some(rec) = rec {
                let txt = rec.formatted_display();
                if !txt.is_empty() {
                    let fg = rec.format.text_color.unwrap_or_else(|| match rec.value {
                        CellValue::Error(_) => Color::rgba(0.98, 0.36, 0.36, 1.0),
                        CellValue::Number(_) => Color::rgba(0.76, 0.90, 1.0, 1.0),
                        _ => theme.foreground,
                    });
                    ctx.text(cx + 6.0, ry + 5.0, cw - 10.0, rh - 6.0, txt, 12.0, fg);
                }
            }

            if coord == grid.active_cell {
                let accent = theme.accent;
                stroke_box(ctx, cx, ry, cw, rh, 2.0, accent);
                ctx.rounded_rect(cx + cw - 5.0, ry + rh - 5.0, 7.0, 7.0, 1.0, accent);
            }
        }
    }

    if let Some(fy) = freeze_line_y {
        ctx.line(0.0, fy, w, fy, 2.0, Color::rgba(0.42, 0.72, 0.98, 0.85));
    }
    ctx.line(ROW_GUTTER_WIDTH, 0.0, ROW_GUTTER_WIDTH, h, 1.5, line_col);
    ctx.line(0.0, COL_HEADER_HEIGHT, w, COL_HEADER_HEIGHT, 1.5, line_col);
}

/// Maps a local canvas pointer coordinate `(x, y)` inside `rect` to the hit [`CellCoord`].
#[must_use]
pub fn hit_test_cell(grid: &SheetGrid, x: f32, y: f32, _rect: Rect) -> Option<CellCoord> {
    if x < ROW_GUTTER_WIDTH || y < COL_HEADER_HEIGHT {
        return None;
    }
    let mut cx = ROW_GUTTER_WIDTH;
    let mut col = grid.scroll_col;
    let hit_col = loop {
        if col >= grid.total_cols {
            return None;
        }
        let cw = grid.col_width(col);
        if x < cx + cw {
            break col;
        }
        cx += cw;
        col += 1;
    };

    let mut cy = COL_HEADER_HEIGHT;
    for r in 0..grid.frozen_rows.min(grid.total_rows) {
        let rh = grid.row_height(r);
        if y < cy + rh {
            return Some(CellCoord::new(r, hit_col));
        }
        cy += rh;
    }
    let mut row = grid.scroll_row.max(grid.frozen_rows);
    loop {
        if row >= grid.total_rows {
            return None;
        }
        let rh = grid.row_height(row);
        if y < cy + rh {
            return Some(CellCoord::new(row, hit_col));
        }
        cy += rh;
        row += 1;
    }
}
