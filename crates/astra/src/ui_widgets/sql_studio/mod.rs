//! Database & SQL Studio Suite (ER Schema Diagram, EXPLAIN ANALYZE Plan Tree, Result Grid & Row Inspector).

pub mod er_diagram;
pub mod explain;
pub mod results;

pub use er_diagram::{
    hit_test_er_table, paint_er_diagram, ColumnDef, ErDiagramState, ForeignKeyEdge, RelationKind,
    TableSchema, ER_COL_ROW_H, ER_HEADER_H, ER_TABLE_W,
};
pub use explain::{query_plan_view, PlanNode, PlanNodeKind, QueryPlanState};
pub use results::{row_inspector_view, sql_result_grid_view, SqlCell, SqlResultSet};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::draw_ctx::DrawCtx;
    use astra_render::{DisplayList, Rect};
    use astra_style_layout::ThemeTokens;

    #[test]
    fn er_diagram_hit_test_move_and_paint_work() {
        let mut er = ErDiagramState::new(
            vec![
                TableSchema {
                    id: 1,
                    name: "users".into(),
                    x: 24.0,
                    y: 24.0,
                    columns: vec![ColumnDef::pk("id", "uuid"), ColumnDef::col("email", "text", false)],
                },
                TableSchema {
                    id: 2,
                    name: "orders".into(),
                    x: 300.0,
                    y: 40.0,
                    columns: vec![ColumnDef::pk("id", "uuid"), ColumnDef::fk("user_id", "uuid")],
                },
            ],
            vec![ForeignKeyEdge {
                from_table: 1,
                from_col: "id".into(),
                to_table: 2,
                to_col: "user_id".into(),
                kind: RelationKind::OneToMany,
            }],
        );
        assert_eq!(hit_test_er_table(&er, 40.0, 40.0), Some(1));
        assert!(er.move_table(2, 320.0, 60.0));
        assert_eq!(er.tables[1].x, 320.0);

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 640.0, 260.0), &mut dl, None);
            paint_er_diagram(&mut ctx, &er, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
    }

    #[test]
    fn explain_plan_bottleneck_and_skew_work() {
        let plan = QueryPlanState::new(
            "SELECT * FROM orders JOIN users ON orders.user_id = users.id",
            vec![
                PlanNode { id: 1, parent_id: None, kind: PlanNodeKind::HashJoin, relation: String::new(), cost_total: 420.0, actual_ms: 48.2, rows_est: 500, rows_actual: 510, filter: None },
                PlanNode { id: 2, parent_id: Some(1), kind: PlanNodeKind::IndexScan, relation: "users".into(), cost_total: 12.0, actual_ms: 2.4, rows_est: 100, rows_actual: 98, filter: None },
                PlanNode { id: 3, parent_id: Some(1), kind: PlanNodeKind::SeqScan, relation: "orders".into(), cost_total: 380.0, actual_ms: 41.0, rows_est: 100, rows_actual: 1200, filter: Some("status = 'open'".into()) },
            ],
        );
        assert_eq!(plan.bottleneck_node_id(), Some(3));
        assert!(plan.nodes[2].estimate_skew_ratio() > 10.0);
    }

    #[test]
    fn sql_result_selection_and_csv_work() {
        let res = SqlResultSet::new(
            vec!["id".into(), "email".into(), "meta".into()],
            vec![vec![
                SqlCell::Int(42),
                SqlCell::Text("clifton@astra.dev".into()),
                SqlCell::Json("{\"tier\":\"pro\",\"seats\":5}".into()),
            ]],
            3.4,
        );
        assert_eq!(res.selected_row_pairs().len(), 3);
        let csv = res.export_csv();
        assert!(csv.contains("id,email,meta"));
        assert!(csv.contains("clifton@astra.dev"));
    }
}
