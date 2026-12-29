//! Dependency-Linked Gantt Chart with Finish-to-Start Cascade, Critical Path, and Milestones.

use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};
use std::collections::BTreeMap;

/// Header height of the Gantt day ruler.
pub const GANTT_HEADER_H: f32 = 26.0;
/// Row height per task in the Gantt chart.
pub const GANTT_ROW_H: f32 = 26.0;
/// Left task-title gutter width.
pub const GANTT_LABEL_W: f32 = 200.0;

/// One scheduled task or milestone on a Gantt timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct GanttTask {
    pub id: u64,
    pub title: String,
    pub assignee: String,
    pub start_day: u16,
    pub duration_days: u16,
    pub progress_pct: f32,
    pub depends_on: Vec<u64>,
    pub is_milestone: bool,
}

impl GanttTask {
    #[must_use]
    pub fn end_day(&self) -> u16 {
        if self.is_milestone {
            self.start_day
        } else {
            self.start_day + self.duration_days.max(1)
        }
    }
}

/// Stateful Gantt project schedule model.
#[derive(Debug, Clone)]
pub struct GanttState {
    pub project_name: String,
    pub total_days: u16,
    pub today_day: u16,
    pub tasks: Vec<GanttTask>,
    pub selected_task: Option<u64>,
    pub show_critical_path: bool,
}

impl GanttState {
    #[must_use]
    pub fn new(project_name: impl Into<String>, total_days: u16, tasks: Vec<GanttTask>) -> Self {
        let first = tasks.first().map(|t| t.id);
        Self {
            project_name: project_name.into(),
            total_days: total_days.max(7),
            today_day: 3,
            tasks,
            selected_task: first,
            show_critical_path: true,
        }
    }

    /// Shifts `task_id` by `delta_days` and cascades any downstream finish-to-start dependents.
    pub fn shift_task(&mut self, task_id: u64, delta_days: i16) -> bool {
        let Some(pos) = self.tasks.iter().position(|t| t.id == task_id) else {
            return false;
        };
        let next_start = (self.tasks[pos].start_day as i32 + delta_days as i32).max(0) as u16;
        self.tasks[pos].start_day = next_start;
        self.enforce_dependencies();
        true
    }

    /// Pushes dependent tasks forward so every finish-to-start edge `pred.end_day <= succ.start_day` holds.
    pub fn enforce_dependencies(&mut self) {
        for _ in 0..self.tasks.len() {
            let mut changed = false;
            let ends: BTreeMap<u64, u16> = self.tasks.iter().map(|t| (t.id, t.end_day())).collect();
            for task in &mut self.tasks {
                for dep in &task.depends_on {
                    if let Some(&pred_end) = ends.get(dep) {
                        if task.start_day < pred_end {
                            task.start_day = pred_end;
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// Computes the critical path (dependency chain ending at the latest finishing task).
    #[must_use]
    pub fn critical_path_ids(&self) -> Vec<u64> {
        let has_dependents = |id: u64| self.tasks.iter().any(|t| t.depends_on.contains(&id));
        let Some(mut cur) = self
            .tasks
            .iter()
            .filter(|t| !has_dependents(t.id))
            .max_by_key(|t| (t.end_day(), t.is_milestone))
            .or_else(|| self.tasks.iter().max_by_key(|t| t.end_day()))
            .map(|t| t.id)
        else {
            return Vec::new();
        };
        let mut chain = vec![cur];
        while let Some(task) = self.tasks.iter().find(|t| t.id == cur) {
            let next = task
                .depends_on
                .iter()
                .filter_map(|dep| self.tasks.iter().find(|t| t.id == *dep))
                .max_by_key(|t| t.end_day())
                .map(|t| t.id);
            match next {
                Some(pid) if !chain.contains(&pid) => {
                    chain.push(pid);
                    cur = pid;
                }
                _ => break,
            }
        }
        chain.reverse();
        chain
    }
}

/// Hit-tests `y` inside `rect` to find the clicked Gantt task ID.
#[must_use]
pub fn hit_test_gantt_row(state: &GanttState, y: f32, _rect: Rect) -> Option<u64> {
    if y < GANTT_HEADER_H {
        return None;
    }
    let row = ((y - GANTT_HEADER_H) / GANTT_ROW_H).floor() as usize;
    state.tasks.get(row).map(|t| t.id)
}

/// Paints the Gantt timeline, dependency connectors, progress bars, milestones, and critical path.
pub fn paint_gantt_chart(ctx: &mut DrawCtx<'_>, state: &GanttState, theme: &ThemeTokens) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.06, 0.07, 0.10, 1.0), 8.0);

    let plot_w = (w - GANTT_LABEL_W - 12.0).max(80.0);
    let day_w = plot_w / state.total_days.max(1) as f32;
    let crit = if state.show_critical_path { state.critical_path_ids() } else { Vec::new() };

    // Header & day grid.
    ctx.rounded_rect(0.0, 0.0, w, GANTT_HEADER_H, 0.0, Color::rgba(0.11, 0.13, 0.18, 1.0));
    ctx.text(8.0, 6.0, GANTT_LABEL_W - 12.0, 16.0, &state.project_name, 11.5, Color::rgba(0.90, 0.92, 0.96, 1.0));
    for d in 0..state.total_days {
        let x = GANTT_LABEL_W + d as f32 * day_w;
        ctx.line(x, GANTT_HEADER_H, x, h, 1.0, Color::rgba(0.18, 0.21, 0.28, 0.50));
        if d % 2 == 0 {
            ctx.text(x + 3.0, 6.0, day_w * 2.0, 14.0, format!("D{}", d + 1), 9.5, Color::rgba(0.62, 0.66, 0.74, 1.0));
        }
    }

    // Today marker.
    let today_x = GANTT_LABEL_W + state.today_day as f32 * day_w;
    ctx.line(today_x, GANTT_HEADER_H, today_x, h, 1.5, Color::rgba(0.96, 0.34, 0.36, 0.85));

    // Dependency connectors.
    let dep_col = Color::rgba(0.56, 0.64, 0.78, 0.70);
    for (row_idx, task) in state.tasks.iter().enumerate() {
        let ty = GANTT_HEADER_H + row_idx as f32 * GANTT_ROW_H + GANTT_ROW_H * 0.5;
        let tx = GANTT_LABEL_W + task.start_day as f32 * day_w;
        for dep_id in &task.depends_on {
            if let Some((pi, pred)) = state.tasks.iter().enumerate().find(|(_, t)| t.id == *dep_id) {
                let py = GANTT_HEADER_H + pi as f32 * GANTT_ROW_H + GANTT_ROW_H * 0.5;
                let px = GANTT_LABEL_W + pred.end_day() as f32 * day_w;
                let elbow_x = (px + 6.0).min(tx);
                ctx.line(px, py, elbow_x, py, 1.2, dep_col);
                ctx.line(elbow_x, py, elbow_x, ty, 1.2, dep_col);
                ctx.line(elbow_x, ty, tx, ty, 1.2, dep_col);
            }
        }
    }

    // Task bars & milestones.
    for (i, task) in state.tasks.iter().enumerate() {
        let y = GANTT_HEADER_H + i as f32 * GANTT_ROW_H;
        if y + GANTT_ROW_H > h {
            break;
        }
        if state.selected_task == Some(task.id) {
            ctx.rounded_rect(2.0, y + 1.0, w - 4.0, GANTT_ROW_H - 2.0, 4.0, Color::rgba(0.22, 0.34, 0.54, 0.45));
        }
        ctx.text(8.0, y + 6.0, GANTT_LABEL_W - 14.0, 15.0, format!("{} ({})", task.title, task.assignee), 10.5, Color::rgba(0.88, 0.90, 0.95, 1.0));

        let bx = GANTT_LABEL_W + task.start_day as f32 * day_w;
        let is_crit = crit.contains(&task.id);
        if task.is_milestone {
            let mcol = if is_crit { Color::rgba(1.0, 0.80, 0.24, 0.98) } else { theme.accent };
            ctx.circle(bx, y + GANTT_ROW_H * 0.5, 6.0, mcol);
        } else {
            let bw = (task.duration_days.max(1) as f32 * day_w).max(10.0);
            let base = if is_crit { Color::rgba(0.84, 0.32, 0.36, 0.55) } else { Color::rgba(0.24, 0.48, 0.84, 0.50) };
            let fill = if is_crit { Color::rgba(0.96, 0.42, 0.34, 0.95) } else { Color::rgba(0.30, 0.64, 0.96, 0.95) };
            ctx.rounded_rect(bx, y + 5.0, bw, GANTT_ROW_H - 10.0, 4.0, base);
            let pw = bw * task.progress_pct.clamp(0.0, 1.0);
            if pw > 2.0 {
                ctx.rounded_rect(bx, y + 5.0, pw, GANTT_ROW_H - 10.0, 4.0, fill);
            }
        }
    }
}
