//! Live Demo: Notion / SiYuan / Logseq + Obsidian Interactive Force-Directed Knowledge Graph.
//!
//! Switch database views (Table / Board / Timeline / Calendar / Gallery), step or
//! drag-pin nodes in the live Obsidian Graph View, and inspect the Block Editor.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_knowledge_graph`

use astra::prelude::*;
use astra::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_style_layout::{Color, ThemeTokens};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

fn seed_workspace() -> (BlockDoc, KnowledgeGraph, DatabaseCollection) {
    let mut d1 = BlockDoc::new("Astra UI");
    d1.insert_block(None, BlockKind::Heading(2), "Knowledge Engine");
    let b2 = d1.insert_block(None, BlockKind::Bullet, "Connects [[Graph View]] and [[Block Editor]] #gui #rust");
    d1.insert_block(Some(b2), BlockKind::Todo { checked: true }, "Add **Obsidian** force physics");
    d1.insert_block(None, BlockKind::Callout { icon: "i".into(), tone: CalloutTone::Tip }, "Live transclusion & hoisting ready.");

    let mut d2 = BlockDoc::new("Graph View");
    d2.insert_block(None, BlockKind::Paragraph, "Uses [[Camera2D]] and [[DrawCtx]] #gui");
    let mut d3 = BlockDoc::new("Block Editor");
    d3.insert_block(None, BlockKind::Paragraph, "Supports [[Slash Commands]] and [[Astra UI]] #rust");

    let mut graph = KnowledgeGraph::from_block_docs(&[&d1, &d2, &d3]);
    graph.settle(40);

    let mut db = DatabaseCollection::new(
        "Roadmap DB",
        vec![
            DatabaseColumn { id: "status".into(), title: "Status".into(), kind: PropertyType::Status },
            DatabaseColumn { id: "dates".into(), title: "Dates".into(), kind: PropertyType::DateRange },
        ],
    );
    let mut v1 = BTreeMap::new();
    v1.insert("status".into(), PropertyValue::Select("Done".into()));
    v1.insert("dates".into(), PropertyValue::DateRange { start_day: 2, end_day: 8 });
    db.add_record("Obsidian Graph", Color::rgba(0.32, 0.58, 0.96, 0.8), v1);

    let mut v2 = BTreeMap::new();
    v2.insert("status".into(), PropertyValue::Select("In Progress".into()));
    v2.insert("dates".into(), PropertyValue::DateRange { start_day: 9, end_day: 16 });
    db.add_record("CRDT Sync", Color::rgba(0.24, 0.78, 0.54, 0.8), v2);

    (d1, graph, db)
}

fn main() {
    let (doc, graph, db) = seed_workspace();
    let doc = Rc::new(RefCell::new(doc));
    let graph = Rc::new(RefCell::new(graph));
    let db = Rc::new(RefCell::new(db));
    let reg = Rc::new(BlockPluginRegistry::with_defaults());
    let db_view = signal(DatabaseViewKind::Board);
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Notion / SiYuan / Logseq + Obsidian Graph View")
        .size(1120.0, 680.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let g_draw = Rc::clone(&graph);
        let g_in = Rc::clone(&graph);

        let graph_canvas = interactive_canvas_view(
            "obsidian_graph_live",
            520.0,
            340.0,
            move |rect, dl| {
                let mut ctx = DrawCtx::new(rect, dl, None);
                g_draw.borrow().paint(&mut ctx, &ThemeTokens::dark());
            },
            move |ev| {
                let mut g = g_in.borrow_mut();
                match ev {
                    CanvasPointerEvent::Move { x, y, rect } => {
                        g.hovered_node = g.hit_test_node(rect.x + x, rect.y + y, rect);
                        tick.update(|n| *n += 1);
                    }
                    CanvasPointerEvent::Down { x, y, rect } => {
                        g.dragging_node = g.hit_test_node(rect.x + x, rect.y + y, rect);
                    }
                    CanvasPointerEvent::Drag { x, y, dx, dy, rect } => {
                        if let Some(id) = g.dragging_node.clone() {
                            let (wx, wy) = g.camera.screen_to_world(rect.x + x, rect.y + y, rect);
                            g.drag_node_to(&id, wx, wy);
                        } else {
                            g.camera.pan_screen(dx, dy);
                        }
                        tick.update(|n| *n += 1);
                    }
                    CanvasPointerEvent::Up { .. } => {
                        g.dragging_node = None;
                    }
                    CanvasPointerEvent::Wheel { x, y, dy, rect, .. } => {
                        let factor = if dy > 0.0 { 0.9 } else { 1.1 };
                        g.camera.zoom_at(factor, rect.x + x, rect.y + y, rect);
                        tick.update(|n| *n += 1);
                    }
                }
            },
        );

        let graph_controls = HStack::new(8.0)
            .push(button("Step Physics").style(ButtonStyle::Primary).on_click({
                let graph = Rc::clone(&graph);
                move || {
                    graph.borrow_mut().settle(8);
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Toggle Arrows").style(ButtonStyle::Secondary).on_click({
                let graph = Rc::clone(&graph);
                move || {
                    let mut g = graph.borrow_mut();
                    g.filter.show_arrows = !g.filter.show_arrows;
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Cycle DB View").style(ButtonStyle::Secondary).on_click(move || {
                db_view.update(|v| {
                    *v = match *v {
                        DatabaseViewKind::Table => DatabaseViewKind::Board,
                        DatabaseViewKind::Board => DatabaseViewKind::Timeline,
                        DatabaseViewKind::Timeline => DatabaseViewKind::Calendar,
                        DatabaseViewKind::Calendar => DatabaseViewKind::Gallery,
                        DatabaseViewKind::Gallery => DatabaseViewKind::Table,
                    };
                });
            }));

        let editor_state = BlockEditorState::new();
        let editor_panel = block_editor_view(&doc.borrow(), &editor_state, &reg, &theme);
        let db_spec = DatabaseViewSpec {
            active_view: db_view.get(),
            group_by_column: Some("status".into()),
            date_column: Some("dates".into()),
            ..DatabaseViewSpec::default()
        };
        let db_panel = database_view_switcher(&db.borrow(), &db_spec, &theme);
        let hud = obsidian_graph_hud(&graph.borrow(), &theme);

        HStack::new(16.0)
            .push(VStack::new(12.0).push(editor_panel).push(db_panel))
            .push(VStack::new(10.0).push(graph_controls).push(graph_canvas).push(hud))
            .pad(16.0)
    });
}
