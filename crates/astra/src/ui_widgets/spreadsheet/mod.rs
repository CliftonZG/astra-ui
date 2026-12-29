//! Spreadsheet & Formula Data Grid Suite (Excel / Google Sheets / Airtable).
//!
//! Provides a sparse virtualized 1M+ row grid (`SheetGrid`), recursive-descent
//! formula engine with topological dependency DAG and `#CYCLE!` detection,
//! Excel drag-fill with relative reference shifting, conditional formatting &
//! inline data bars, pivot summaries, CSV export, and GPU canvas rendering.

pub mod formula;
pub mod model;
pub mod ops;
pub mod render;
pub mod views;

pub use formula::{evaluate_formula, formula_dependencies, recalculate_sheet};
pub use model::{
    parse_literal, CellCoord, CellError, CellFormat, CellRange, CellRecord, CellValue,
    ConditionalRule, NumberFormat, SheetGrid,
};
pub use ops::{drag_fill, export_sheet_csv, pivot_summary, shift_formula_refs, PivotRow};
pub use render::{hit_test_cell, paint_spreadsheet_grid, COL_HEADER_HEIGHT, ROW_GUTTER_WIDTH};
pub use views::{formula_bar_view, pivot_summary_view, sheet_tabs_view};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::draw_ctx::DrawCtx;
    use astra_render::{DisplayList, Rect};
    use astra_style_layout::{Color, ThemeTokens};

    #[test]
    fn a1_roundtrip_and_multi_letter_columns() {
        assert_eq!(CellCoord::new(0, 0).to_a1(), "A1");
        assert_eq!(CellCoord::new(11, 25).to_a1(), "Z12");
        assert_eq!(CellCoord::new(0, 26).to_a1(), "AA1");
        assert_eq!(CellCoord::parse_a1("aa1"), Some(CellCoord::new(0, 26)));
        assert_eq!(CellCoord::parse_a1("$B$4"), Some(CellCoord::new(3, 1)));
        assert_eq!(CellCoord::parse_a1("A0"), None);
    }

    #[test]
    fn formula_dag_recalc_and_cycle_detection() {
        let mut sheet = SheetGrid::new("Budget");
        sheet.set_raw(CellCoord::new(0, 0), "10");
        sheet.set_raw(CellCoord::new(1, 0), "25");
        sheet.set_raw(CellCoord::new(2, 0), "=SUM(A1:A2)");
        sheet.set_raw(CellCoord::new(3, 0), "=IF(A3>30, A3*2, 0)");
        recalculate_sheet(&mut sheet);
        assert_eq!(sheet.value_at(CellCoord::new(2, 0)), &CellValue::Number(35.0));
        assert_eq!(sheet.value_at(CellCoord::new(3, 0)), &CellValue::Number(70.0));

        // Introduce cycle B1 -> B2 -> B1.
        sheet.set_raw(CellCoord::new(0, 1), "=B2+1");
        sheet.set_raw(CellCoord::new(1, 1), "=B1+1");
        recalculate_sheet(&mut sheet);
        assert_eq!(
            sheet.value_at(CellCoord::new(0, 1)),
            &CellValue::Error(CellError::Cycle)
        );
    }

    #[test]
    fn drag_fill_shifts_relative_refs_and_keeps_absolute_refs() {
        let mut sheet = SheetGrid::new("Sales");
        sheet.set_raw(CellCoord::new(0, 0), "100");
        sheet.set_raw(CellCoord::new(1, 0), "200");
        sheet.set_raw(CellCoord::new(0, 2), "0.1"); // Tax rate in $C$1
        sheet.set_raw(CellCoord::new(0, 1), "=A1*$C$1");
        drag_fill(
            &mut sheet,
            CellCoord::new(0, 1),
            CellRange::new(CellCoord::new(0, 1), CellCoord::new(1, 1)),
        );
        assert_eq!(sheet.raw_at(CellCoord::new(1, 1)), "=A2*$C$1");
        assert_eq!(sheet.value_at(CellCoord::new(1, 1)), &CellValue::Number(20.0));
    }

    #[test]
    fn pivot_summary_and_csv_export_work() {
        let mut sheet = SheetGrid::new("Data");
        sheet.set_raw(CellCoord::new(0, 0), "Team");
        sheet.set_raw(CellCoord::new(0, 1), "Spend");
        sheet.set_raw(CellCoord::new(1, 0), "Eng");
        sheet.set_raw(CellCoord::new(1, 1), "400");
        sheet.set_raw(CellCoord::new(2, 0), "Eng");
        sheet.set_raw(CellCoord::new(2, 1), "600");
        sheet.set_raw(CellCoord::new(3, 0), "Design");
        sheet.set_raw(CellCoord::new(3, 1), "300");

        let pivot = pivot_summary(&sheet, 1, 3, 0, 1);
        assert_eq!(pivot.len(), 2);
        assert_eq!(pivot[1].group, "Eng");
        assert_eq!(pivot[1].sum, 1000.0);

        let csv = export_sheet_csv(&sheet);
        assert!(csv.contains("Team,Spend"));
        assert!(csv.contains("Eng,600"));
    }

    #[test]
    fn virtualized_paint_and_hit_test_work() {
        let mut sheet = SheetGrid::new("Grid");
        sheet.set_raw(CellCoord::new(0, 0), "Item");
        sheet.set_raw(CellCoord::new(1, 0), "42");
        sheet.rules.push(ConditionalRule::DataBar {
            range: CellRange::new(CellCoord::new(1, 0), CellCoord::new(1, 0)),
            max_value: 100.0,
            color: Color::rgba(0.28, 0.72, 0.98, 0.35),
        });
        let rect = Rect::new(0.0, 0.0, 600.0, 300.0);
        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(rect, &mut dl, None);
            paint_spreadsheet_grid(&mut ctx, &sheet, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
        assert_eq!(
            hit_test_cell(&sheet, ROW_GUTTER_WIDTH + 10.0, COL_HEADER_HEIGHT + 10.0, rect),
            Some(CellCoord::new(0, 0))
        );
    }
}
