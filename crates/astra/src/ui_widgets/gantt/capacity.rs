//! Team Resource Capacity Heatmap & Daily Allocation Aggregator.

use crate::ui::{container, hstack, vstack};
use crate::ui_widgets::gantt::schedule::GanttState;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};
use std::collections::BTreeMap;

/// Computes daily allocated hours per assignee across `0..state.total_days`.
#[must_use]
pub fn compute_resource_load(state: &GanttState, hours_per_task_day: f32) -> Vec<(String, Vec<f32>)> {
    let days = state.total_days as usize;
    let mut map: BTreeMap<String, Vec<f32>> = BTreeMap::new();
    for task in &state.tasks {
        if task.is_milestone {
            continue;
        }
        let entry = map
            .entry(task.assignee.clone())
            .or_insert_with(|| vec![0.0; days]);
        let start = (task.start_day as usize).min(days);
        let end = (task.end_day() as usize).min(days);
        for slot in &mut entry[start..end] {
            *slot += hours_per_task_day;
        }
    }
    map.into_iter().collect()
}

/// Renders the team capacity utilization heatmap highlighting overallocated days (`> 8h`).
#[must_use]
pub fn resource_capacity_view(state: &GanttState, theme: &ThemeTokens) -> impl View {
    let loads = compute_resource_load(state, 6.0);
    let mut col = vstack(5.0).push(Text::new("Resource Capacity Heatmap (6h/task-day; red > 8h)").font_size(13.0));

    for (assignee, daily) in loads {
        let overloaded = daily.iter().filter(|&&h| h > 8.0).count();
        let mut row = hstack(5.0).push(Text::new(format!("{assignee} ({overloaded}d over)")).font_size(11.0));
        for &hrs in daily.iter().take(14) {
            let bg = if hrs > 8.0 {
                Color::rgba(0.76, 0.20, 0.24, 0.85)
            } else if hrs >= 6.0 {
                Color::rgba(0.18, 0.50, 0.34, 0.75)
            } else if hrs > 0.0 {
                Color::rgba(0.22, 0.34, 0.54, 0.60)
            } else {
                theme.background
            };
            row = row.push(
                container(Text::new(format!("{hrs:.0}h")).font_size(9.5))
                    .pad(4.0)
                    .rounded(3.0)
                    .background(bg),
            );
        }
        col = col.push(row);
    }

    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
