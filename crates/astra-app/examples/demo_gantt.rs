//! Live Demo: Gantt & Resource Scheduler
//! (Dependency-Linked Timeline, Critical Path, Finish-to-Start Cascade, and Team Capacity Heatmap).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_gantt`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_render::Rect;
use astra_style_layout::ThemeTokens;
use std::cell::RefCell;
use std::rc::Rc;

fn seed_gantt() -> GanttState {
    GanttState::new(
        "Astra UI v1.0 Launch Plan",
        14,
        vec![
            GanttTask { id: 1, title: "RFC & API Freeze".into(), assignee: "Clifton".into(), start_day: 0, duration_days: 3, progress_pct: 1.0, depends_on: vec![], is_milestone: false },
            GanttTask { id: 2, title: "WGPU Text Atlas".into(), assignee: "Clifton".into(), start_day: 2, duration_days: 4, progress_pct: 0.75, depends_on: vec![1], is_milestone: false },
            GanttTask { id: 3, title: "Design Tokens v3".into(), assignee: "Maya".into(), start_day: 1, duration_days: 3, progress_pct: 1.0, depends_on: vec![], is_milestone: false },
            GanttTask { id: 4, title: "Accessibility Audit".into(), assignee: "Elena".into(), start_day: 4, duration_days: 3, progress_pct: 0.40, depends_on: vec![3], is_milestone: false },
            GanttTask { id: 5, title: "Release Integration".into(), assignee: "Clifton".into(), start_day: 6, duration_days: 4, progress_pct: 0.25, depends_on: vec![2, 4], is_milestone: false },
            GanttTask { id: 6, title: "v1.0 Public Launch".into(), assignee: "Maya".into(), start_day: 10, duration_days: 0, progress_pct: 0.0, depends_on: vec![5], is_milestone: true },
        ],
    )
}

fn main() {
    let tick = signal(0_u64);
    let gantt = Rc::new(RefCell::new(seed_gantt()));

    let critical_path = signal(true);
    let task_filter = signal(String::new());
    let cfg = AppConfig::default()
        .title("Astra UI — Gantt & Resource Scheduler")
        .size(1160.0, 620.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let bump = move || tick.update(|n| *n += 1);

        let g_draw = Rc::clone(&gantt);
        let g_ptr = Rc::clone(&gantt);
        let gantt_canvas = interactive_canvas_view(
            "gantt_schedule_canvas",
            1100.0,
            240.0,
            move |rect, dl| {
                let mut ctx = DrawCtx::new(rect, dl, None);
                paint_gantt_chart(&mut ctx, &g_draw.borrow(), &ThemeTokens::dark());
            },
            move |ev| {
                if let CanvasPointerEvent::Down { y, .. } = ev {
                    let mut g = g_ptr.borrow_mut();
                    if let Some(id) = hit_test_gantt_row(&g, y, Rect::new(0.0, 0.0, 1100.0, 240.0)) {
                        g.selected_task = Some(id);
                        bump();
                    }
                }
            },
        );

        let toolbar = HStack::new(8.0)
            .push(button("Shift +1 Day (Cascade)").style(ButtonStyle::Primary).on_click({
                let gantt = Rc::clone(&gantt);
                move || {
                    let mut g = gantt.borrow_mut();
                    if let Some(id) = g.selected_task {
                        g.shift_task(id, 1);
                    }
                    bump();
                }
            }))
            .push(button("Shift -1 Day").style(ButtonStyle::Secondary).on_click({
                let gantt = Rc::clone(&gantt);
                move || {
                    let mut g = gantt.borrow_mut();
                    if let Some(id) = g.selected_task {
                        g.shift_task(id, -1);
                    }
                    bump();
                }
            }))
            .push(button("+25% Progress").style(ButtonStyle::Secondary).on_click({
                let gantt = Rc::clone(&gantt);
                move || {
                    let mut g = gantt.borrow_mut();
                    if let Some(id) = g.selected_task {
                        if let Some(t) = g.tasks.iter_mut().find(|t| t.id == id) {
                            t.progress_pct = (t.progress_pct + 0.25).min(1.0);
                        }
                    }
                    bump();
                }
            }))
            .push(button("Toggle Critical Path").style(ButtonStyle::Secondary).on_click({
                let gantt = Rc::clone(&gantt);
                move || {
                    let mut g = gantt.borrow_mut();
                    g.show_critical_path = !g.show_critical_path;
                    bump();
                }
            }));

        gantt.borrow_mut().show_critical_path = critical_path.get();
        container(
            VStack::new(10.0)
                .push(Text::new("Gantt & Resource Scheduler").font_size(17.0))
                .push(toolbar)
                .push(
                    HStack::new(12.0)
                        .push(checkbox_bind("Critical Path", critical_path))
                        .push(text_field_bind("Filter tasks...", task_filter).width(240.0)),
                )
                .push(Text::new("Tip: Click any task row to select it, then shift it to see downstream dependencies cascade.").font_size(11.0))
                .push(gantt_canvas)
                .push(resource_capacity_view(&gantt.borrow(), &theme)),
        )
        .pad(14.0)
        .background(theme.background)
    });
}
