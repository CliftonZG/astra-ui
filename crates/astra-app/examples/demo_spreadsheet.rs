//! Live Demo: Excel / Airtable Spreadsheet & Formula Grid Engine.
//!
//! Click cells to inspect live formulas in the Formula Bar, drag across cells to
//! select ranges, wheel-scroll through the virtualized 1M-row grid, bump values
//! to watch topological DAG recalculation, toggle Freeze Panes, trigger Excel
//! Drag-Fill, and inspect the live Pivot Summary & CSV export.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_spreadsheet`

use astra::prelude::*;
use astra::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_style_layout::{Color, ThemeTokens};
use std::cell::RefCell;
use std::rc::Rc;

fn seed_sheet() -> SheetGrid {
    let mut s = SheetGrid::new("Q4 Budget");
    s.col_widths.insert(0, 130.0);
    s.col_widths.insert(1, 100.0);
    s.col_widths.insert(2, 110.0);
    s.col_widths.insert(3, 115.0);
    s.col_widths.insert(4, 125.0);
    s.col_widths.insert(5, 110.0);

    let headers = ["Item", "Team", "Units", "Unit Price", "Total (=C*D)", "Tier (=IF)"];
    for (c, h) in headers.iter().enumerate() {
        s.set_raw(CellCoord::new(0, c), *h);
        s.set_format(
            CellCoord::new(0, c),
            CellFormat { bold: true, ..CellFormat::default() },
        );
    }

    let rows = [
        ("GPU Nodes", "Infra", "4", "1250"),
        ("Design Kit", "Design", "6", "320"),
        ("CI Runners", "Infra", "8", "480"),
        ("User Tests", "Product", "12", "190"),
    ];
    for (idx, (item, team, qty, price)) in rows.iter().enumerate() {
        let r = idx + 1;
        s.set_raw(CellCoord::new(r, 0), *item);
        s.set_raw(CellCoord::new(r, 1), *team);
        s.set_raw(CellCoord::new(r, 2), *qty);
        s.set_raw(CellCoord::new(r, 3), *price);
        s.set_format(CellCoord::new(r, 3), CellFormat { number: NumberFormat::Currency, ..CellFormat::default() });
        s.set_raw(CellCoord::new(r, 4), format!("=C{}*D{}", r + 1, r + 1));
        s.set_format(CellCoord::new(r, 4), CellFormat { number: NumberFormat::Currency, ..CellFormat::default() });
        s.set_raw(CellCoord::new(r, 5), format!("=IF(E{}>3000, \"Major\", \"Standard\")", r + 1));
    }

    // Summary row (row index 5 -> Excel row 6).
    s.set_raw(CellCoord::new(5, 0), "GRAND TOTAL");
    s.set_raw(CellCoord::new(5, 2), "=SUM(C2:C5)");
    s.set_raw(CellCoord::new(5, 3), "=AVG(D2:D5)");
    s.set_format(CellCoord::new(5, 3), CellFormat { number: NumberFormat::Currency, ..CellFormat::default() });
    s.set_raw(CellCoord::new(5, 4), "=SUM(E2:E5)");
    s.set_format(CellCoord::new(5, 4), CellFormat { number: NumberFormat::Currency, bold: true, ..CellFormat::default() });
    s.set_raw(CellCoord::new(5, 5), "=COUNT(E2:E5)");

    // Conditional formatting: inline data bars on Total (E2:E5) + highlight > $3,000.
    s.rules.push(ConditionalRule::DataBar {
        range: CellRange::new(CellCoord::new(1, 4), CellCoord::new(4, 4)),
        max_value: 6_000.0,
        color: Color::rgba(0.28, 0.68, 0.98, 0.35),
    });
    s.rules.push(ConditionalRule::GreaterThan {
        range: CellRange::new(CellCoord::new(1, 4), CellCoord::new(4, 4)),
        threshold: 3_000.0,
        fill: Color::rgba(0.24, 0.78, 0.52, 0.16),
    });

    s.active_cell = CellCoord::new(5, 4);
    s.selection = CellRange::new(CellCoord::new(5, 4), CellCoord::new(5, 4));
    recalculate_sheet(&mut s);
    s
}

fn main() {
    let sheet = Rc::new(RefCell::new(seed_sheet()));
    let formula_input = signal("=C2*D2".to_owned());
    let freeze_row1 = signal(false);
    let status = signal("Click any cell to inspect its formula • Drag to select a range • Wheel to scroll".to_string());
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Spreadsheet & Formula Grid Demo")
        .size(1060.0, 660.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let s_draw = Rc::clone(&sheet);
        let s_in = Rc::clone(&sheet);

        let grid_canvas = interactive_canvas_view(
            "spreadsheet_live_canvas",
            740.0,
            390.0,
            move |rect, dl| {
                let mut ctx = DrawCtx::new(rect, dl, None);
                paint_spreadsheet_grid(&mut ctx, &s_draw.borrow(), &ThemeTokens::dark());
            },
            move |ev| {
                let mut s = s_in.borrow_mut();
                match ev {
                    CanvasPointerEvent::Down { x, y, rect } => {
                        if let Some(c) = hit_test_cell(&s, x, y, rect) {
                            s.active_cell = c;
                            s.selection = CellRange::new(c, c);
                            status.set(format!("Selected {} (raw: '{}')", c.to_a1(), s.raw_at(c)));
                            tick.update(|n| *n += 1);
                        }
                    }
                    CanvasPointerEvent::Drag { x, y, rect, .. } => {
                        if let Some(c) = hit_test_cell(&s, x, y, rect) {
                            s.selection.end = c;
                            tick.update(|n| *n += 1);
                        }
                    }
                    CanvasPointerEvent::Wheel { dy, .. } => {
                        if dy > 0.0 {
                            s.scroll_row = (s.scroll_row + 2).min(s.total_rows - 1);
                        } else {
                            s.scroll_row = s.scroll_row.saturating_sub(2);
                        }
                        tick.update(|n| *n += 1);
                    }
                    _ => {}
                }
            },
        );

        sheet.borrow_mut().frozen_rows = usize::from(freeze_row1.get());
        let toolbar = HStack::new(8.0)
            .push(checkbox_bind("Freeze Row 1", freeze_row1))
            .push(text_field_bind("Formula...", formula_input).width(220.0))
            .push(button("Bump GPU Units +1").style(ButtonStyle::Primary).on_click({
                let sheet = Rc::clone(&sheet);
                move || {
                    let mut s = sheet.borrow_mut();
                    let cur = s.value_at(CellCoord::new(1, 2)).as_number().unwrap_or(0.0);
                    s.set_raw(CellCoord::new(1, 2), format!("{}", cur + 1.0));
                    recalculate_sheet(&mut s);
                    status.set("Updated C2 → recalculated E2, F2, C6, E6 via DAG".into());
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Drag-Fill Formula ↓").style(ButtonStyle::Secondary).on_click({
                let sheet = Rc::clone(&sheet);
                move || {
                    let mut s = sheet.borrow_mut();
                    s.set_raw(CellCoord::new(6, 0), "Bonus Reserve");
                    s.set_raw(CellCoord::new(6, 1), "Infra");
                    s.set_raw(CellCoord::new(6, 2), "2");
                    s.set_raw(CellCoord::new(6, 3), "600");
                    drag_fill(
                        &mut s,
                        CellCoord::new(4, 4),
                        CellRange::new(CellCoord::new(4, 4), CellCoord::new(6, 4)),
                    );
                    status.set("Drag-filled =C5*D5 downward with relative ref shifting".into());
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Toggle Freeze Row 1").style(ButtonStyle::Secondary).on_click({
                let sheet = Rc::clone(&sheet);
                move || {
                    let mut s = sheet.borrow_mut();
                    s.frozen_rows = if s.frozen_rows == 0 { 1 } else { 0 };
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Export CSV").style(ButtonStyle::Ghost).on_click({
                let sheet = Rc::clone(&sheet);
                move || {
                    let csv = export_sheet_csv(&sheet.borrow());
                    status.set(format!("Exported {} bytes of CSV ({} rows)", csv.len(), csv.lines().count()));
                }
            }));

        let s_ref = sheet.borrow();
        let fbar = formula_bar_view(&s_ref, &theme);
        let pivot = pivot_summary(&s_ref, 1, 4, 1, 4);
        let pivot_card = pivot_summary_view("Pivot by Team (Spend)", &pivot, &theme);
        let tabs = sheet_tabs_view(&["Q4 Budget", "Headcount", "Pivot"], 0, &theme);

        VStack::new(10.0)
            .push(Text::new("Spreadsheet & Formula Grid • 1M-Row Sparse Virtualized Engine").font_size(15.0))
            .push(toolbar)
            .push(fbar)
            .push(HStack::new(14.0).push(grid_canvas).push(pivot_card))
            .push(tabs)
            .push(Text::new(status.get()).font_size(12.0))
            .pad(16.0)
    });
}
