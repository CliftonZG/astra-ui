//! Live Demo: Database & SQL Studio
//! (Interactive ER Schema Diagram, EXPLAIN ANALYZE Plan Tree, and Result Grid + JSONB Row Inspector).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_sql_studio`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_style_layout::ThemeTokens;
use std::cell::RefCell;
use std::rc::Rc;

fn seed_er() -> ErDiagramState {
    ErDiagramState::new(
        vec![
            TableSchema {
                id: 1,
                name: "users".into(),
                x: 24.0,
                y: 28.0,
                columns: vec![
                    ColumnDef::pk("id", "uuid"),
                    ColumnDef::col("email", "text", false),
                    ColumnDef::col("plan", "varchar", false),
                    ColumnDef::col("created_at", "timestamptz", false),
                ],
            },
            TableSchema {
                id: 2,
                name: "orders".into(),
                x: 290.0,
                y: 24.0,
                columns: vec![
                    ColumnDef::pk("id", "uuid"),
                    ColumnDef::fk("user_id", "uuid"),
                    ColumnDef::col("total_cents", "bigint", false),
                    ColumnDef::col("status", "text", false),
                    ColumnDef::col("metadata", "jsonb", true),
                ],
            },
            TableSchema {
                id: 3,
                name: "order_items".into(),
                x: 560.0,
                y: 36.0,
                columns: vec![
                    ColumnDef::pk("id", "uuid"),
                    ColumnDef::fk("order_id", "uuid"),
                    ColumnDef::col("sku", "text", false),
                    ColumnDef::col("qty", "int4", false),
                ],
            },
        ],
        vec![
            ForeignKeyEdge {
                from_table: 1,
                from_col: "id".into(),
                to_table: 2,
                to_col: "user_id".into(),
                kind: RelationKind::OneToMany,
            },
            ForeignKeyEdge {
                from_table: 2,
                from_col: "id".into(),
                to_table: 3,
                to_col: "order_id".into(),
                kind: RelationKind::OneToMany,
            },
        ],
    )
}

fn seed_plan(indexed: bool) -> QueryPlanState {
    if indexed {
        QueryPlanState::new(
            "SELECT o.id, u.email, o.total_cents, o.metadata FROM orders o JOIN users u ON o.user_id = u.id WHERE o.status = 'paid' LIMIT 50;",
            vec![
                PlanNode { id: 1, parent_id: None, kind: PlanNodeKind::Limit, relation: String::new(), cost_total: 24.8, actual_ms: 4.12, rows_est: 50, rows_actual: 50, filter: None },
                PlanNode { id: 2, parent_id: Some(1), kind: PlanNodeKind::HashJoin, relation: String::new(), cost_total: 24.2, actual_ms: 3.95, rows_est: 120, rows_actual: 118, filter: None },
                PlanNode { id: 3, parent_id: Some(2), kind: PlanNodeKind::IndexScan, relation: "orders_status_idx".into(), cost_total: 14.0, actual_ms: 2.10, rows_est: 120, rows_actual: 118, filter: Some("status = 'paid'".into()) },
                PlanNode { id: 4, parent_id: Some(2), kind: PlanNodeKind::IndexScan, relation: "users_pkey".into(), cost_total: 8.4, actual_ms: 1.15, rows_est: 100, rows_actual: 100, filter: None },
            ],
        )
    } else {
        QueryPlanState::new(
            "SELECT o.id, u.email, o.total_cents, o.metadata FROM orders o JOIN users u ON o.user_id = u.id WHERE o.status = 'paid' LIMIT 50;",
            vec![
                PlanNode { id: 1, parent_id: None, kind: PlanNodeKind::Limit, relation: String::new(), cost_total: 642.0, actual_ms: 68.40, rows_est: 50, rows_actual: 50, filter: None },
                PlanNode { id: 2, parent_id: Some(1), kind: PlanNodeKind::HashJoin, relation: String::new(), cost_total: 640.0, actual_ms: 68.10, rows_est: 120, rows_actual: 118, filter: None },
                PlanNode { id: 3, parent_id: Some(2), kind: PlanNodeKind::SeqScan, relation: "orders".into(), cost_total: 612.0, actual_ms: 62.50, rows_est: 120, rows_actual: 2400, filter: Some("status = 'paid'".into()) },
                PlanNode { id: 4, parent_id: Some(2), kind: PlanNodeKind::IndexScan, relation: "users_pkey".into(), cost_total: 8.4, actual_ms: 1.15, rows_est: 100, rows_actual: 100, filter: None },
            ],
        )
    }
}

fn seed_results() -> SqlResultSet {
    SqlResultSet::new(
        vec!["id".into(), "email".into(), "total_cents".into(), "status".into(), "metadata".into()],
        vec![
            vec![
                SqlCell::Text("ord_8812".into()),
                SqlCell::Text("clifton@astra.dev".into()),
                SqlCell::Int(14_900),
                SqlCell::Text("paid".into()),
                SqlCell::Json("{\"region\":\"sg\",\"coupon\":\"LAUNCH20\"}".into()),
            ],
            vec![
                SqlCell::Text("ord_8813".into()),
                SqlCell::Text("maya@astra.dev".into()),
                SqlCell::Int(29_900),
                SqlCell::Text("paid".into()),
                SqlCell::Json("{\"region\":\"us-west\",\"seats\":4}".into()),
            ],
            vec![
                SqlCell::Text("ord_8814".into()),
                SqlCell::Text("elena@astra.dev".into()),
                SqlCell::Int(9_900),
                SqlCell::Text("pending".into()),
                SqlCell::Null,
            ],
        ],
        4.12,
    )
}

fn main() {
    let tick = signal(0_u64);
    let indexed = signal(false);
    let sql_query = signal(
        "SELECT o.id, u.email, o.total_cents FROM orders o WHERE o.status = 'paid' LIMIT 50;"
            .to_owned(),
    );
    let er = Rc::new(RefCell::new(seed_er()));
    let plan = Rc::new(RefCell::new(seed_plan(false)));
    let results = Rc::new(RefCell::new(seed_results()));

    let cfg = AppConfig::default()
        .title("Astra UI — Database & SQL Studio")
        .size(1200.0, 760.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let is_idx = indexed.get();
        let theme = ThemeTokens::dark();
        let bump = move || tick.update(|n| *n += 1);

        let er_draw = Rc::clone(&er);
        let er_ptr = Rc::clone(&er);
        let er_canvas = interactive_canvas_view(
            "sql_er_diagram",
            820.0,
            210.0,
            move |rect, dl| {
                let mut ctx = DrawCtx::new(rect, dl, None);
                paint_er_diagram(&mut ctx, &er_draw.borrow(), &ThemeTokens::dark());
            },
            move |ev| {
                if let CanvasPointerEvent::Down { x, y, .. } = ev {
                    let mut diagram = er_ptr.borrow_mut();
                    if let Some(id) = hit_test_er_table(&diagram, x, y) {
                        diagram.selected_table = Some(id);
                    } else if let Some(sel) = diagram.selected_table {
                        diagram.move_table(sel, x - ER_TABLE_W * 0.5, y - ER_HEADER_H * 0.5);
                    }
                    bump();
                }
            },
        );

        let toolbar = HStack::new(8.0)
            .push(checkbox_bind("Use Index Scan", indexed))
            .push(button(if is_idx { "Drop Index (Simulate SeqScan)" } else { "Add Index on orders(status)" }).style(ButtonStyle::Primary).on_click({
                let plan = Rc::clone(&plan);
                move || {
                    let next = !indexed.get();
                    indexed.set(next);
                    *plan.borrow_mut() = seed_plan(next);
                    bump();
                }
            }))
            .push(button("Next Result Row").style(ButtonStyle::Secondary).on_click({
                let results = Rc::clone(&results);
                move || {
                    let mut r = results.borrow_mut();
                    if !r.rows.is_empty() {
                        let next = (r.selected_row.unwrap_or(0) + 1) % r.rows.len();
                        r.selected_row = Some(next);
                    }
                    bump();
                }
            }));

        let bottom = HStack::new(12.0)
            .push(sql_result_grid_view(&results.borrow(), &theme))
            .push(row_inspector_view(&results.borrow(), &theme));

        *plan.borrow_mut() = seed_plan(indexed.get());

        container(
            VStack::new(10.0)
                .push(Text::new("Database & SQL Studio — ER Schema, EXPLAIN ANALYZE & Results").font_size(17.0))
                .push(toolbar)
                .push(text_field_bind("SQL query...", sql_query).fill_width())
                .push(Text::new("Tip: Click a table card to select it, then click open canvas space to reposition it.").font_size(11.0))
                .push(er_canvas)
                .push(query_plan_view(&plan.borrow(), &theme))
                .push(bottom),
        )
        .pad(14.0)
        .background(theme.background)
    });
}
