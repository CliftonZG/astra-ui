//! Interactive pointer and keyboard state transitions for native declarative controls:
//! `SegmentedControl`, `TabRow`, `RadioGroup`, and `Chip`.
//!
//! Keeps [`crate::events`] and [`crate::AstraApp`] lean while ensuring every painted control
//! responds immediately to both clicks and roving keyboard navigation.

use super::control_drag::format_num;
use crate::events::EventOutcome;
use crate::AstraApp;

impl AstraApp {
    /// Applies control-specific primary click selection/toggling on `node_id` at `(x, y)`.
    /// Returns the refined action identifier when the click updated control state.
    pub(crate) fn handle_control_pointer_click(
        &mut self,
        node_id: u64,
        x: f32,
        y: f32,
        base_action: Option<String>,
    ) -> Option<String> {
        use astra_widgets::ControlState as CS;
        let rect = self.layout.rect(node_id)?;
        let is_rtl = self.layout.effective_rtl(node_id);
        if self
            .nodes
            .get(&node_id)
            .is_none_or(|n| n.modifiers.enabled == Some(false))
        {
            return None;
        }
        let callback = base_action
            .as_ref()
            .filter(|id| astra_widgets::is_click_action(id))
            .cloned();
        let Some(state) = self.control_state_mut(node_id) else {
            return base_action;
        };
        let mut dropdown_hit_update: Option<(bool, usize)> = None;
        let action = match state {
            CS::Segmented(s) => {
                if s.segments.is_empty() || rect.width <= 0.0 {
                    return base_action;
                }
                let inner_x = rect.x + 2.0;
                let inner_w = (rect.width - 4.0).max(1.0);
                let frac = ((x - inner_x) / inner_w).clamp(0.0, 0.9999);
                let logical_frac = if is_rtl { 1.0 - frac } else { frac };
                let idx = ((logical_frac * s.segments.len() as f32) as usize)
                    .min(s.segments.len() - 1);
                s.selected_index = idx;
                indexed_action(base_action, "segmented", node_id, idx)
            }
            CS::TabRow(t) => {
                if t.tabs.is_empty() || rect.width <= 0.0 {
                    return base_action;
                }
                let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 0.9999);
                let logical_frac = if is_rtl { 1.0 - frac } else { frac };
                let idx = ((logical_frac * t.tabs.len() as f32) as usize).min(t.tabs.len() - 1);
                t.active_index = idx;
                indexed_action(base_action, "tab", node_id, idx)
            }
            CS::RadioGroup(r) => {
                if r.options.is_empty() || rect.height <= 0.0 {
                    return base_action;
                }
                let frac = ((y - rect.y) / rect.height.max(1.0)).clamp(0.0, 0.9999);
                let idx = ((frac * r.options.len() as f32) as usize).min(r.options.len() - 1);
                r.selected_index = Some(idx);
                indexed_action(base_action, "radio", node_id, idx)
            }
            CS::Chip { selected } => {
                *selected = !*selected;
                base_action.unwrap_or_else(|| format!("chip:{node_id}"))
            }
            CS::Spinbox(s) => {
                let btn_w = (rect.height - 2.0).clamp(16.0, 26.0);
                let dir = if x < rect.x + btn_w {
                    -1.0
                } else if x > rect.x + rect.width - btn_w {
                    1.0
                } else {
                    return base_action;
                };
                s.value = (s.value + dir * s.step).clamp(s.min, s.max);
                format!(
                    "{}:{}",
                    base_action.unwrap_or_else(|| format!("spinbox:{node_id}")),
                    s.format_value()
                )
            }
            CS::Dropdown(d) => {
                if d.open && !d.options.is_empty() && y > rect.y + rect.height {
                    let row_h = (rect.height - 4.0).clamp(24.0, 30.0);
                    let menu_top = rect.y + rect.height + 8.0;
                    let idx = (((y - menu_top).max(0.0) / row_h) as usize)
                        .min(d.options.len().min(8) - 1);
                    d.open = false;
                    d.selected_index = Some(idx);
                    dropdown_hit_update = Some((false, 0));
                    indexed_action(base_action, "dropdown", node_id, idx)
                } else {
                    let was_open = d.open;
                    d.open = !d.open;
                    dropdown_hit_update = Some((d.open, d.options.len()));
                    base_action.unwrap_or_else(|| {
                        format!(
                            "dropdown:{node_id}:{}",
                            if was_open { "close" } else { "open" }
                        )
                    })
                }
            }
            CS::RangeSlider(r) => {
                let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                let target = if is_rtl { 1.0 - frac } else { frac };
                if (target - r.low_frac).abs() <= (target - r.high_frac).abs() {
                    r.low_frac = target.min(r.high_frac);
                } else {
                    r.high_frac = target.max(r.low_frac);
                }
                format!(
                    "{}:{:.2}..{:.2}",
                    base_action.unwrap_or_else(|| format!("range:{node_id}")),
                    r.low_frac,
                    r.high_frac
                )
            }
            _ => return base_action,
        };
        if let Some((open, count)) = dropdown_hit_update {
            self.hit_targets
                .set_target_rect(node_id, dropdown_hit_rect(rect, open, count));
        }
        self.commit_control_state(node_id);
        Some(callback.unwrap_or(action))
    }

    /// Handles roving keyboard navigation (`Arrow*`, `Home`, `End`, `Enter`/`Space`) for
    /// focused native controls.
    pub(crate) fn handle_control_key_down(
        &mut self,
        node_id: u64,
        key: &str,
    ) -> Option<EventOutcome> {
        use astra_widgets::ControlState as CS;
        let is_rtl = self.layout.effective_rtl(node_id);
        let node = self.nodes.get(&node_id)?;
        if node.modifiers.enabled == Some(false) {
            return None;
        }
        let base_action = node.modifiers.on_click.clone();
        let callback = base_action
            .as_ref()
            .filter(|id| astra_widgets::is_click_action(id))
            .cloned();
        let state = self.control_state_mut(node_id)?;
        let mut dropdown_hit_update: Option<(bool, usize)> = None;
        let action = match state {
            CS::Segmented(s) => {
                let next = step_horizontal_index(key, s.selected_index, s.segments.len(), is_rtl)?;
                s.selected_index = next;
                indexed_action(base_action, "segmented", node_id, next)
            }
            CS::TabRow(t) => {
                let next = step_horizontal_index(key, t.active_index, t.tabs.len(), is_rtl)?;
                t.active_index = next;
                indexed_action(base_action, "tab", node_id, next)
            }
            CS::RadioGroup(r) => {
                let next =
                    step_vertical_index(key, r.selected_index.unwrap_or(0), r.options.len())?;
                r.selected_index = Some(next);
                indexed_action(base_action, "radio", node_id, next)
            }
            CS::Chip { selected }
                if key.eq_ignore_ascii_case("Enter")
                    || key == " "
                    || key.eq_ignore_ascii_case("Space") =>
            {
                *selected = !*selected;
                base_action.unwrap_or_else(|| format!("chip:{node_id}"))
            }
            CS::Spinbox(s) => {
                s.value = match key {
                    "ArrowUp" | "ArrowRight" => (s.value + s.step).clamp(s.min, s.max),
                    "ArrowDown" | "ArrowLeft" => (s.value - s.step).clamp(s.min, s.max),
                    "Home" if s.min.is_finite() => s.min,
                    "End" if s.max.is_finite() => s.max,
                    _ => return None,
                };
                format!(
                    "{}:{}",
                    base_action.unwrap_or_else(|| format!("spinbox:{node_id}")),
                    s.format_value()
                )
            }
            CS::Knob(k) => {
                k.normalized = match key {
                    "ArrowUp" | "ArrowRight" => (k.normalized + 0.05).clamp(0.0, 1.0),
                    "ArrowDown" | "ArrowLeft" => (k.normalized - 0.05).clamp(0.0, 1.0),
                    "Home" => 0.0,
                    "End" => 1.0,
                    _ => return None,
                };
                format!(
                    "{}:{:.2}",
                    base_action.unwrap_or_else(|| format!("knob:{node_id}")),
                    k.normalized
                )
            }
            CS::DragValue(d) => {
                d.value = match key {
                    "ArrowUp" | "ArrowRight" => (d.value + d.speed).clamp(d.min, d.max),
                    "ArrowDown" | "ArrowLeft" => (d.value - d.speed).clamp(d.min, d.max),
                    "Home" if d.min.is_finite() => d.min,
                    "End" if d.max.is_finite() => d.max,
                    _ => return None,
                };
                format!(
                    "{}:{}",
                    base_action.unwrap_or_else(|| format!("drag_value:{node_id}")),
                    format_num(d.value)
                )
            }
            CS::Dropdown(d) => {
                if d.options.is_empty() {
                    return None;
                }
                let len = d.options.len();
                let (next_open, next_sel) = match key {
                    "ArrowDown" => (d.open, Some(d.selected_index.map_or(0, |i| (i + 1) % len))),
                    "ArrowUp" => (
                        d.open,
                        Some(d.selected_index.map_or(len - 1, |i| (i + len - 1) % len)),
                    ),
                    "Escape" => (false, d.selected_index),
                    "Enter" | " " | "Space" => (!d.open, d.selected_index),
                    _ => return None,
                };
                d.open = next_open;
                d.selected_index = next_sel;
                dropdown_hit_update = Some((next_open, len));
                let sel_s = next_sel.map_or_else(|| "-".to_owned(), |i| i.to_string());
                format!(
                    "{}:{sel_s}",
                    base_action.unwrap_or_else(|| format!("dropdown:{node_id}"))
                )
            }
            CS::RangeSlider(r) => {
                match key {
                    "ArrowRight" => r.low_frac = (r.low_frac + 0.05).min(r.high_frac),
                    "ArrowLeft" => r.low_frac = (r.low_frac - 0.05).max(0.0),
                    "Home" => r.low_frac = 0.0,
                    "End" => r.low_frac = r.high_frac,
                    _ => return None,
                }
                format!(
                    "{}:{:.2}..{:.2}",
                    base_action.unwrap_or_else(|| format!("range:{node_id}")),
                    r.low_frac,
                    r.high_frac
                )
            }
            _ => return None,
        };
        if let Some((open, count)) = dropdown_hit_update {
            if let Some(rect) = self.layout.rect(node_id) {
                self.hit_targets
                    .set_target_rect(node_id, dropdown_hit_rect(rect, open, count));
            }
        }
        self.commit_control_state(node_id);
        Some(EventOutcome {
            action: Some(callback.unwrap_or(action)),
            needs_redraw: true,
            handled: true,
        })
    }
}

fn dropdown_hit_rect(
    rect: astra_style_layout::LayoutRect,
    open: bool,
    option_count: usize,
) -> astra_render::Rect {
    let trigger = astra_render::Rect::new(rect.x, rect.y, rect.width, rect.height);
    if !open || option_count == 0 {
        return trigger;
    }
    let viewport = astra_render::Rect::new(0.0, 0.0, f32::INFINITY, f32::INFINITY);
    let (menu, _) = crate::painter::anchored_dropdown_popup_rect(trigger, viewport, option_count);
    trigger.union(menu)
}

fn indexed_action(base: Option<String>, prefix: &str, node_id: u64, idx: usize) -> String {
    match base {
        Some(b) => format!("{b}:{idx}"),
        None => format!("{prefix}:{node_id}:{idx}"),
    }
}

fn step_horizontal_index(key: &str, cur: usize, len: usize, rtl: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match key {
        "ArrowRight" => Some(if rtl {
            (cur + len - 1) % len
        } else {
            (cur + 1) % len
        }),
        "ArrowLeft" => Some(if rtl {
            (cur + 1) % len
        } else {
            (cur + len - 1) % len
        }),
        "Home" => Some(0),
        "End" => Some(len - 1),
        _ => None,
    }
}

fn step_vertical_index(key: &str, cur: usize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match key {
        "ArrowDown" => Some((cur + 1) % len),
        "ArrowUp" => Some((cur + len - 1) % len),
        "Home" => Some(0),
        "End" => Some(len - 1),
        _ => None,
    }
}
