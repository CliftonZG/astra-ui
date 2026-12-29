//! Gantt & Resource Scheduler Suite (Dependency-Linked Timeline, Critical Path, Capacity Heatmap).

pub mod capacity;
pub mod schedule;

pub use capacity::{compute_resource_load, resource_capacity_view};
pub use schedule::{
    hit_test_gantt_row, paint_gantt_chart, GanttState, GanttTask, GANTT_HEADER_H, GANTT_LABEL_W,
    GANTT_ROW_H,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::draw_ctx::DrawCtx;
    use astra_render::{DisplayList, Rect};
    use astra_style_layout::ThemeTokens;

    #[test]
    fn gantt_critical_path_cascade_and_paint_work() {
        let mut gantt = GanttState::new(
            "Astra 1.0",
            14,
            vec![
                GanttTask { id: 1, title: "Spec".into(), assignee: "Maya".into(), start_day: 0, duration_days: 3, progress_pct: 1.0, depends_on: vec![], is_milestone: false },
                GanttTask { id: 2, title: "Build".into(), assignee: "Clifton".into(), start_day: 3, duration_days: 5, progress_pct: 0.6, depends_on: vec![1], is_milestone: false },
                GanttTask { id: 3, title: "Ship".into(), assignee: "Maya".into(), start_day: 8, duration_days: 0, progress_pct: 0.0, depends_on: vec![2], is_milestone: true },
            ],
        );
        assert_eq!(gantt.critical_path_ids(), vec![1, 2, 3]);
        assert!(gantt.shift_task(1, 2));
        assert_eq!(gantt.tasks[1].start_day, 5);
        assert_eq!(gantt.tasks[2].start_day, 10);

        let rect = Rect::new(0.0, 0.0, 720.0, 180.0);
        assert_eq!(hit_test_gantt_row(&gantt, GANTT_HEADER_H + 5.0, rect), Some(1));

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(rect, &mut dl, None);
            paint_gantt_chart(&mut ctx, &gantt, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
    }

    #[test]
    fn resource_capacity_detects_overallocation() {
        let gantt = GanttState::new(
            "Sprint 12",
            10,
            vec![
                GanttTask { id: 1, title: "Task A".into(), assignee: "Clifton".into(), start_day: 0, duration_days: 3, progress_pct: 0.5, depends_on: vec![], is_milestone: false },
                GanttTask { id: 2, title: "Task B".into(), assignee: "Clifton".into(), start_day: 1, duration_days: 3, progress_pct: 0.2, depends_on: vec![], is_milestone: false },
            ],
        );
        let loads = compute_resource_load(&gantt, 6.0);
        assert_eq!(loads[0].0, "Clifton");
        assert_eq!(loads[0].1[1], 12.0);
        let _ = resource_capacity_view(&gantt, &ThemeTokens::dark());
    }
}
