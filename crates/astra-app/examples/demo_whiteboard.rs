//! Live Demo: Excalidraw / Apple Freeform Infinite Whiteboard.
//!
//! Drag to move selected shapes (with smart alignment snap guides), scroll wheel to
//! zoom around cursor, or switch tools to add sketchy boxes & sticky notes.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_whiteboard`

use astra::prelude::*;
use astra::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};
use std::cell::RefCell;
use std::rc::Rc;

fn seed_editor() -> BoardEditor {
    let mut ed = BoardEditor::new();
    let a = ed.scene.add_element(
        Rect::new(-220.0, -90.0, 150.0, 84.0),
        BoardShape::Rect { radius: 10.0 },
        "Astra Core",
        Color::rgba(0.92, 0.94, 0.98, 1.0),
        Color::rgba(0.24, 0.56, 0.96, 0.35),
        RoughStyle::sketchy(11),
    );
    let b = ed.scene.add_element(
        Rect::new(40.0, -90.0, 150.0, 84.0),
        BoardShape::Diamond,
        "Layout",
        Color::rgba(0.96, 0.80, 0.24, 1.0),
        Color::rgba(0.96, 0.80, 0.24, 0.24),
        RoughStyle::sketchy(29),
    );
    let _c = ed.scene.add_element(
        Rect::new(-60.0, 50.0, 160.0, 88.0),
        BoardShape::StickyNote,
        "Drag me to snap!",
        Color::rgba(0.12, 0.12, 0.14, 1.0),
        Color::rgba(0.98, 0.88, 0.42, 0.92),
        RoughStyle::crisp(),
    );
    ed.scene.add_connector(
        ConnectorEndpoint::Bound { target: a, side: AnchorSide::Right },
        ConnectorEndpoint::Bound { target: b, side: AnchorSide::Left },
        ConnectorRouting::Orthogonal,
        Color::rgba(0.82, 0.88, 0.98, 0.95),
        RoughStyle::sketchy(7),
    );
    ed
}

fn main() {
    let editor = Rc::new(RefCell::new(seed_editor()));
    let status = signal("Drag shapes to test snap guides • Wheel to zoom • Hand tool to pan".to_string());
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Excalidraw / Freeform Infinite Whiteboard")
        .size(980.0, 640.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let ed_draw = Rc::clone(&editor);
        let ed_input = Rc::clone(&editor);

        let board = interactive_canvas_view(
            "whiteboard_live_canvas",
            920.0,
            510.0,
            move |rect, dl| {
                let mut ctx = DrawCtx::new(rect, dl, None);
                ed_draw.borrow().render(&mut ctx, &ThemeTokens::dark());
            },
            move |ev| {
                let mut ed = ed_input.borrow_mut();
                match ev {
                    CanvasPointerEvent::Down { x, y, rect } => {
                        let (wx, wy) = ed.camera.screen_to_world(rect.x + x, rect.y + y, rect);
                        ed.selected.clear();
                        if let Some(hit) = ed.hit_test_world(wx, wy) {
                            ed.selected.insert(hit);
                            status.set(format!("Selected element #{hit:?}"));
                        }
                        tick.update(|n| *n += 1);
                    }
                    CanvasPointerEvent::Drag { dx, dy, .. } => {
                        if ed.tool == BoardTool::Hand || ed.selected.is_empty() {
                            ed.camera.pan_screen(dx, dy);
                        } else {
                            let z = ed.camera.zoom.max(0.1);
                            let guides = ed.move_selection(dx / z, dy / z, 8.0);
                            if !guides.is_empty() {
                                status.set(format!("Snapped to {} alignment guide(s)", guides.len()));
                            }
                        }
                        tick.update(|n| *n += 1);
                    }
                    CanvasPointerEvent::Wheel { x, y, dy, rect, .. } => {
                        let factor = if dy > 0.0 { 0.9 } else { 1.1 };
                        ed.camera.zoom_at(factor, rect.x + x, rect.y + y, rect);
                        tick.update(|n| *n += 1);
                    }
                    _ => {}
                }
            },
        );

        let cur_tool = editor.borrow().tool;
        let toolbar = HStack::new(8.0)
            .push(
                button("Select")
                    .style(if cur_tool == BoardTool::Select { ButtonStyle::Primary } else { ButtonStyle::Secondary })
                    .selected(cur_tool == BoardTool::Select)
                    .on_click({
                        let editor = Rc::clone(&editor);
                        move || {
                            editor.borrow_mut().tool = BoardTool::Select;
                            tick.update(|n| *n += 1);
                        }
                    }),
            )
            .push(
                button("Hand (Pan)")
                    .style(if cur_tool == BoardTool::Hand { ButtonStyle::Primary } else { ButtonStyle::Secondary })
                    .selected(cur_tool == BoardTool::Hand)
                    .on_click({
                        let editor = Rc::clone(&editor);
                        move || {
                            editor.borrow_mut().tool = BoardTool::Hand;
                            tick.update(|n| *n += 1);
                        }
                    }),
            )
            .push(button("+ Sticky Note").style(ButtonStyle::Secondary).on_click({
                let editor = Rc::clone(&editor);
                move || {
                    let count = editor.borrow().scene.elements_sorted().len() as f32;
                    editor.borrow_mut().scene.add_element(
                        Rect::new(-140.0 + count * 24.0, 120.0, 130.0, 76.0),
                        BoardShape::StickyNote,
                        format!("Note #{}", count as usize + 1),
                        Color::rgba(0.1, 0.1, 0.12, 1.0),
                        Color::rgba(0.56, 0.92, 0.72, 0.92),
                        RoughStyle::crisp(),
                    );
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Export SVG").style(ButtonStyle::Ghost).on_click({
                let editor = Rc::clone(&editor);
                move || {
                    let svg = editor.borrow().scene.export_svg();
                    status.set(format!("Exported {} bytes of SVG", svg.len()));
                }
            }));

        VStack::new(10.0)
            .push(toolbar)
            .push(board)
            .push(Text::new(status.get()).font_size(12.0))
            .pad(16.0)
    });
}
