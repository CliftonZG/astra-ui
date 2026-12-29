//! Notion-style multi-view database GUI projections & OCP [`DatabaseViewRegistry`].
//!
//! Renders Table, Kanban Board, Timeline (Gantt), Calendar, and Gallery views
//! over a single [`DatabaseCollection`].

use super::database_model::{
    ColumnAggregation, DatabaseCollection, DatabaseRecord, DatabaseViewKind, DatabaseViewSpec,
    PropertyValue,
};
use crate::ui::{button, container, divider, hstack, text, vstack};
use astra_style_layout::ThemeTokens;
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};
use std::collections::BTreeMap;

/// Open/Closed trait for registering custom database projection views.
pub trait DatabaseViewRenderer: Send + Sync {
    fn id(&self) -> &str;
    fn label(&self) -> &str;
    fn render(
        &self,
        collection: &DatabaseCollection,
        spec: &DatabaseViewSpec,
        theme: &ThemeTokens,
    ) -> ViewNode;
}

/// Registry of custom database view renderers.
#[derive(Default)]
pub struct DatabaseViewRegistry {
    custom: BTreeMap<String, Box<dyn DatabaseViewRenderer>>,
}

impl DatabaseViewRegistry {
    pub fn register<R: DatabaseViewRenderer + 'static>(&mut self, renderer: R) {
        self.custom.insert(renderer.id().to_string(), Box::new(renderer));
    }

    #[must_use]
    pub fn render_custom(
        &self,
        id: &str,
        collection: &DatabaseCollection,
        spec: &DatabaseViewSpec,
        theme: &ThemeTokens,
    ) -> Option<ViewNode> {
        self.custom.get(id).map(|r| r.render(collection, spec, theme))
    }
}

/// Renders the unified Notion database shell with view switcher tabs + active projection.
#[must_use]
pub fn database_view_switcher(
    collection: &DatabaseCollection,
    spec: &DatabaseViewSpec,
    theme: &ThemeTokens,
) -> ViewNode {
    let mut tabs = hstack(6.0);
    for (kind, label) in [
        (DatabaseViewKind::Table, "Table"),
        (DatabaseViewKind::Board, "Board"),
        (DatabaseViewKind::Timeline, "Timeline"),
        (DatabaseViewKind::Calendar, "Calendar"),
        (DatabaseViewKind::Gallery, "Gallery"),
    ] {
        let is_active = spec.active_view == kind;
        let style = if is_active {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Ghost
        };
        tabs = tabs.push(
            button(label)
                .style(style)
                .selected(is_active)
                .on_click_id(format!("db:view:{label}")),
        );
    }

    let body = match spec.active_view {
        DatabaseViewKind::Table => db_table_view(collection, spec, theme),
        DatabaseViewKind::Board => db_kanban_view(collection, spec, theme),
        DatabaseViewKind::Timeline => db_timeline_view(collection, spec, theme),
        DatabaseViewKind::Calendar => db_calendar_view(collection, spec, theme),
        DatabaseViewKind::Gallery => db_gallery_view(collection, spec, theme),
    };

    let mut next_id = 1u64;
    container(
        vstack(10.0)
            .push(text(&collection.name).font_size(20.0))
            .push(tabs)
            .push(divider())
            .push(body),
    )
    .pad(12.0)
    .rounded(12.0)
    .background(theme.background)
    .into_node(&mut next_id)
}

#[must_use]
pub fn db_table_view(
    collection: &DatabaseCollection,
    spec: &DatabaseViewSpec,
    theme: &ThemeTokens,
) -> ViewNode {
    let rows = collection.query(spec);
    let mut table = vstack(4.0);
    let mut header = hstack(12.0).push(text("Title").font_size(12.0));
    for col in &collection.columns {
        header = header.push(text(&col.title).font_size(12.0));
    }
    table = table.push(header).push(divider());

    for rec in &rows {
        let mut r = hstack(12.0).push(text(&rec.title).font_size(13.0));
        for col in &collection.columns {
            let val = rec
                .values
                .get(&col.id)
                .map_or_else(|| "—".to_string(), PropertyValue::display_string);
            r = r.push(text(val).font_size(12.5));
        }
        table = table.push(container(r).pad(6.0).rounded(6.0).background(theme.surface));
    }

    let count = collection.aggregate("", ColumnAggregation::Count) as usize;
    table = table.push(text(format!("Count: {count}")).font_size(11.0));
    let mut next_id = 100u64;
    table.into_node(&mut next_id)
}

#[must_use]
pub fn db_kanban_view(
    collection: &DatabaseCollection,
    spec: &DatabaseViewSpec,
    theme: &ThemeTokens,
) -> ViewNode {
    let group_col = spec
        .group_by_column
        .as_deref()
        .or_else(|| collection.columns.first().map(|c| c.id.as_str()))
        .unwrap_or("");
    let mut groups: BTreeMap<String, Vec<&DatabaseRecord>> = BTreeMap::new();
    for rec in collection.query(spec) {
        let key = rec
            .values
            .get(group_col)
            .map_or_else(|| "Unassigned".into(), PropertyValue::as_group_key);
        groups.entry(key).or_default().push(rec);
    }

    let mut board = hstack(12.0);
    for (group_name, cards) in groups {
        let mut col = vstack(6.0).push(text(format!("{group_name} ({})", cards.len())).font_size(13.0));
        for card in cards {
            col = col.push(
                container(text(&card.title).font_size(13.0))
                    .pad(8.0)
                    .rounded(8.0)
                    .background(theme.background),
            );
        }
        board = board.push(container(col).pad(10.0).rounded(10.0).background(theme.surface));
    }
    let mut next_id = 200u64;
    board.into_node(&mut next_id)
}

#[must_use]
pub fn db_timeline_view(
    collection: &DatabaseCollection,
    spec: &DatabaseViewSpec,
    _theme: &ThemeTokens,
) -> ViewNode {
    let date_col = spec.date_column.as_deref().unwrap_or("dates");
    let mut lanes = vstack(6.0);
    for rec in collection.query(spec) {
        let span = match rec.values.get(date_col) {
            Some(PropertyValue::DateRange { start_day, end_day }) => {
                format!("Day {start_day} → Day {end_day}")
            }
            _ => "Unscheduled".into(),
        };
        let bar = hstack(10.0)
            .push(text(&rec.title).font_size(13.0))
            .push(
                container(text(span).font_size(11.0))
                    .pad(4.0)
                    .rounded(6.0)
                    .background(rec.cover_color),
            );
        lanes = lanes.push(bar);
    }
    let mut next_id = 300u64;
    lanes.into_node(&mut next_id)
}

#[must_use]
pub fn db_calendar_view(
    collection: &DatabaseCollection,
    spec: &DatabaseViewSpec,
    theme: &ThemeTokens,
) -> ViewNode {
    let date_col = spec.date_column.as_deref().unwrap_or("dates");
    let mut by_day: BTreeMap<u8, Vec<&str>> = BTreeMap::new();
    for rec in collection.query(spec) {
        if let Some(PropertyValue::DateRange { start_day, .. }) = rec.values.get(date_col) {
            by_day.entry(*start_day).or_default().push(&rec.title);
        }
    }
    let mut grid = vstack(6.0);
    for week in 0..4u8 {
        let mut row = hstack(6.0);
        for d in 1..=7u8 {
            let day = week * 7 + d;
            let items = by_day.get(&day).map_or(0, Vec::len);
            let label = if items > 0 { format!("{day} ({items})") } else { format!("{day}") };
            row = row.push(
                container(text(label).font_size(11.0))
                    .pad(6.0)
                    .rounded(6.0)
                    .background(theme.surface),
            );
        }
        grid = grid.push(row);
    }
    let mut next_id = 400u64;
    grid.into_node(&mut next_id)
}

#[must_use]
pub fn db_gallery_view(
    collection: &DatabaseCollection,
    spec: &DatabaseViewSpec,
    theme: &ThemeTokens,
) -> ViewNode {
    let mut row = hstack(10.0);
    for rec in collection.query(spec) {
        let card = vstack(6.0)
            .push(
                container(text(" ").font_size(16.0))
                    .pad(14.0)
                    .rounded(8.0)
                    .background(rec.cover_color),
            )
            .push(text(&rec.title).font_size(13.0));
        row = row.push(container(card).pad(10.0).rounded(10.0).background(theme.surface));
    }
    let mut next_id = 500u64;
    row.into_node(&mut next_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::database_model::{DatabaseColumn, PropertyType};
    use astra_style_layout::Color;

    #[test]
    fn multi_view_database_query_aggregate_kanban_and_timeline_ops() {
        let mut db = DatabaseCollection::new(
            "Sprint Board",
            vec![
                DatabaseColumn { id: "status".into(), title: "Status".into(), kind: PropertyType::Status },
                DatabaseColumn { id: "points".into(), title: "Points".into(), kind: PropertyType::Number },
                DatabaseColumn { id: "dates".into(), title: "Dates".into(), kind: PropertyType::DateRange },
            ],
        );
        let mut v1 = BTreeMap::new();
        v1.insert("status".into(), PropertyValue::Select("Todo".into()));
        v1.insert("points".into(), PropertyValue::Number(5.0));
        v1.insert("dates".into(), PropertyValue::DateRange { start_day: 2, end_day: 6 });
        let id1 = db.add_record("Build Graph View", Color::rgba(0.3, 0.5, 0.9, 1.0), v1);

        let mut v2 = BTreeMap::new();
        v2.insert("status".into(), PropertyValue::Select("Done".into()));
        v2.insert("points".into(), PropertyValue::Number(3.0));
        v2.insert("dates".into(), PropertyValue::DateRange { start_day: 8, end_day: 12 });
        let _id2 = db.add_record("Block Editor", Color::rgba(0.2, 0.7, 0.5, 1.0), v2);

        assert!((db.aggregate("points", ColumnAggregation::Sum) - 8.0).abs() < 1e-6);
        assert!((db.aggregate("points", ColumnAggregation::Average) - 4.0).abs() < 1e-6);
        assert!(db.move_card_to_group(id1, "status", "In Progress"));
        assert!(db.shift_record_dates(id1, "dates", 3));
        assert_eq!(
            db.records[0].values.get("dates"),
            Some(&PropertyValue::DateRange { start_day: 5, end_day: 9 })
        );

        let theme = ThemeTokens::dark();
        for view_kind in [
            DatabaseViewKind::Table,
            DatabaseViewKind::Board,
            DatabaseViewKind::Timeline,
            DatabaseViewKind::Calendar,
            DatabaseViewKind::Gallery,
        ] {
            let spec = DatabaseViewSpec {
                active_view: view_kind,
                group_by_column: Some("status".into()),
                date_column: Some("dates".into()),
                ..DatabaseViewSpec::default()
            };
            let _v = database_view_switcher(&db, &spec, &theme);
        }
    }
}
