//! Declarative Astra UI chrome for spreadsheets: Formula Bar, Sheet Tabs,
//! and Pivot Summary strip.

use super::model::SheetGrid;
use super::ops::PivotRow;
use crate::ui::{container, hstack, vstack};
use astra_style_layout::ThemeTokens;
use astra_widgets::{Text, View, ViewExt};

/// Renders the Excel/Sheets formula bar showing the active cell Name Box (`B4`),
/// raw `fx` formula/input, and evaluated display value.
#[must_use]
pub fn formula_bar_view(grid: &SheetGrid, theme: &ThemeTokens) -> impl View {
    let active = grid.active_cell;
    let raw = grid.raw_at(active);
    let evaluated = grid
        .cells
        .get(&active)
        .map_or_else(String::new, |c| c.formatted_display());
    let (r0, c0, r1, c1) = grid.selection.bounds();
    let range_label = if r0 == r1 && c0 == c1 {
        active.to_a1()
    } else {
        format!(
            "{}:{}",
            super::model::CellCoord::new(r0, c0).to_a1(),
            super::model::CellCoord::new(r1, c1).to_a1()
        )
    };

    container(
        hstack(12.0)
            .push(
                container(Text::new(range_label).font_size(12.5))
                    .pad(6.0)
                    .rounded(6.0)
                    .background(theme.background),
            )
            .push(Text::new("fx").font_size(13.0))
            .push(Text::new(if raw.is_empty() { "(empty)" } else { raw }).font_size(12.5))
            .push(Text::new(format!("→ {evaluated}")).font_size(12.0)),
    )
    .pad(8.0)
    .rounded(8.0)
    .background(theme.surface)
}

/// Renders the bottom workbook sheet tabs bar.
#[must_use]
pub fn sheet_tabs_view(sheet_names: &[&str], active_idx: usize, theme: &ThemeTokens) -> impl View {
    let mut row = hstack(6.0);
    for (idx, name) in sheet_names.iter().enumerate() {
        let bg = if idx == active_idx {
            theme.accent
        } else {
            theme.surface
        };
        row = row.push(
            container(Text::new(*name).font_size(12.0))
                .pad(6.0)
                .rounded(6.0)
                .background(bg),
        );
    }
    row
}

/// Renders a compact Airtable/Excel Pivot Summary card from [`PivotRow`] results.
#[must_use]
pub fn pivot_summary_view(title: &str, rows: &[PivotRow], theme: &ThemeTokens) -> impl View {
    let mut col = vstack(6.0).push(Text::new(title).font_size(13.0));
    for r in rows {
        col = col.push(
            hstack(14.0)
                .push(Text::new(&r.group).font_size(12.0))
                .push(Text::new(format!("n={}", r.count)).font_size(11.5))
                .push(Text::new(format!("Sum: {:.2}", r.sum)).font_size(12.0))
                .push(Text::new(format!("Avg: {:.2}", r.avg)).font_size(12.0)),
        );
    }
    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
