//! Interactive pointer and keyboard state transitions for native declarative controls:
//! `SegmentedControl`, `TabRow`, `RadioGroup`, and `Chip`.
//!
//! Keeps [`crate::events`] and [`crate::AstraApp`] lean while ensuring every painted control
//! responds immediately to both clicks and roving keyboard navigation.

use crate::events::EventOutcome;
use crate::AstraApp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ControlDragKind {
    RangeLower,
    RangeUpper,
    Knob,
    DragValue,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ControlDrag {
    node_id: u64,
    kind: ControlDragKind,
    anchor_x: f32,
    anchor_y: f32,
    start_val: f64,
}

/// Grouped transient pointer/modifier interaction state on [`AstraApp`].
#[derive(Debug, Clone, Default)]
pub(crate) struct InteractionState {
    pub(crate) dragging_control: Option<ControlDrag>,
    pub(crate) dragging_text_id: Option<u64>,
    pub(crate) dragging_split_id: Option<u64>,
    /// Pointer start `(x, y)` and pre-drag ratio captured when a divider drag begins.
    pub(crate) split_drag_origin: Option<(f32, f32, f32)>,
    /// Tab-drag capture (mirrors `dragging_split_id`); `None` when idle.
    pub(crate) dragging_tab: Option<crate::layout::dock_input::DragTab>,
    pub(crate) shift_held: bool,
}

impl InteractionState {
    pub(crate) fn clear_drags(&mut self) {
        self.dragging_control = None;
        self.dragging_text_id = None;
        self.dragging_split_id = None;
        self.split_drag_origin = None;
        self.dragging_tab = None;
    }

    pub(crate) fn clear_node(&mut self, id: u64) {
        if self.dragging_text_id == Some(id) {
            self.dragging_text_id = None;
        }
        if self.dragging_split_id == Some(id) {
            self.dragging_split_id = None;
            self.split_drag_origin = None;
        }
        if self
            .dragging_tab
            .as_ref()
            .is_some_and(|d| d.tab_node_id == id)
        {
            self.dragging_tab = None;
        }
        if self
            .dragging_control
            .as_ref()
            .is_some_and(|d| d.node_id == id)
        {
            self.dragging_control = None;
        }
    }

    #[must_use]
    pub(crate) fn is_dragging_split(&self) -> bool {
        self.dragging_split_id.is_some() || self.split_drag_origin.is_some()
    }

    #[must_use]
    pub(crate) fn has_active_drag(&self) -> bool {
        self.dragging_text_id.is_some()
            || self.dragging_split_id.is_some()
            || self.dragging_tab.is_some()
            || self.dragging_control.is_some()
    }

    #[must_use]
    pub(crate) const fn precision_scale(&self) -> f64 {
        if self.shift_held {
            0.2
        } else {
            1.0
        }
    }
}

impl AstraApp {
    /// Synchronizes `self.control_states[node_id]` from the live `ViewNode` in `self.nodes` so
    /// [`AstraApp::control_state`] never drifts after clicks, drags, or keyboard updates.
    fn sync_control_state(&mut self, node_id: u64) {
        if let Some(node) = self.nodes.get(&node_id) {
            if let Some(cs) = astra_widgets::ControlState::from_node_parts(
                &node.kind,
                node.label.as_deref().unwrap_or(""),
                node.modifiers.selected,
            ) {
                self.control_states.insert(node_id, cs);
            }
        }
    }

    /// Captures a pointer drag for `RangeSlider`, `Knob`, or `DragValue` when pressed.
    pub(crate) fn begin_control_drag(&mut self, node_id: u64, x: f32, y: f32) {
        let Some(rect) = self.layout.rect(node_id) else {
            return;
        };
        let is_rtl = self.layout.effective_rtl(node_id);
        let Some(node) = self.nodes.get(&node_id) else {
            return;
        };
        if node.modifiers.enabled == Some(false) {
            return;
        }
        let drag = match node.kind.as_str() {
            "RangeSlider" => {
                let raw = node.label.as_deref().unwrap_or("0.0..1.0");
                let (lo, hi) = astra_widgets::RangeSlider::decode_fractions(raw);
                let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                let target = if is_rtl { 1.0 - frac } else { frac };
                let kind = if (target - lo).abs() <= (target - hi).abs() {
                    ControlDragKind::RangeLower
                } else {
                    ControlDragKind::RangeUpper
                };
                ControlDrag {
                    node_id,
                    kind,
                    anchor_x: x,
                    anchor_y: y,
                    start_val: if kind == ControlDragKind::RangeLower {
                        f64::from(lo)
                    } else {
                        f64::from(hi)
                    },
                }
            }
            "Knob" => {
                let cur = node
                    .label
                    .as_deref()
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or(0.5);
                ControlDrag {
                    node_id,
                    kind: ControlDragKind::Knob,
                    anchor_x: x,
                    anchor_y: y,
                    start_val: cur,
                }
            }
            "DragValue" => {
                let (cur, _, _, _, _) =
                    astra_widgets::DragValue::decode_label(node.label.as_deref().unwrap_or("0"));
                ControlDrag {
                    node_id,
                    kind: ControlDragKind::DragValue,
                    anchor_x: x,
                    anchor_y: y,
                    start_val: cur,
                }
            }
            _ => return,
        };
        self.interaction.dragging_control = Some(drag);
    }

    /// Updates an active `RangeSlider`, `Knob`, or `DragValue` pointer drag.
    pub(crate) fn drag_control(&mut self, x: f32, y: f32) -> (bool, Option<String>) {
        let Some(drag) = self.interaction.dragging_control else {
            return (false, None);
        };
        let Some(rect) = self.layout.rect(drag.node_id) else {
            return (false, None);
        };
        let is_rtl = self.layout.effective_rtl(drag.node_id);
        let Some(node) = self.nodes.get_mut(&drag.node_id) else {
            return (false, None);
        };
        let base_action = node.modifiers.on_click.clone();
        match drag.kind {
            ControlDragKind::RangeLower | ControlDragKind::RangeUpper => {
                let raw = node.label.as_deref().unwrap_or("0.0..1.0");
                let (mut lo, mut hi) = astra_widgets::RangeSlider::decode_fractions(raw);
                let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                let target = if is_rtl { 1.0 - frac } else { frac };
                if drag.kind == ControlDragKind::RangeLower {
                    lo = target.min(hi);
                } else {
                    hi = target.max(lo);
                }
                node.label = Some(format!("{lo:.4}..{hi:.4}").into());
                self.render.mark_paint_dirty(drag.node_id);
                let action = format!(
                    "{}:{lo:.2}..{hi:.2}",
                    base_action.unwrap_or_else(|| format!("range:{}", drag.node_id))
                );
                self.sync_control_state(drag.node_id);
                (true, Some(action))
            }
            ControlDragKind::Knob => {
                // Upward vertical drag increases knob value (Shift = 0.2x fine precision).
                let precision = self.interaction.precision_scale();
                let dy = drag.anchor_y - y;
                let next = (drag.start_val + f64::from(dy) * 0.005 * precision).clamp(0.0, 1.0);
                node.label = Some(format!("{next:.4}").into());
                self.render.mark_paint_dirty(drag.node_id);
                let action = format!(
                    "{}:{next:.2}",
                    base_action.unwrap_or_else(|| format!("knob:{}", drag.node_id))
                );
                self.sync_control_state(drag.node_id);
                (true, Some(action))
            }
            ControlDragKind::DragValue => {
                let precision = self.interaction.precision_scale();
                let (_, mn, mx, speed, suf) =
                    astra_widgets::DragValue::decode_label(node.label.as_deref().unwrap_or("0"));
                let dx = f64::from(x - drag.anchor_x);
                let next = (drag.start_val + dx * speed * 0.25 * precision).clamp(mn, mx);
                node.label = Some(format!("{next}\x1f{mn}\x1f{mx}\x1f{speed}\x1f{suf}").into());
                self.render.mark_paint_dirty(drag.node_id);
                let action = format!(
                    "{}:{}",
                    base_action.unwrap_or_else(|| format!("drag_value:{}", drag.node_id)),
                    format_num(next)
                );
                self.sync_control_state(drag.node_id);
                (true, Some(action))
            }
        }
    }

    /// Releases any active control drag capture.
    pub(crate) fn end_control_drag(&mut self) -> bool {
        self.interaction.dragging_control.take().is_some()
    }

    /// Cancels an active control drag on `Escape`, restoring its pre-drag value.
    pub(crate) fn cancel_control_drag(&mut self) -> Option<EventOutcome> {
        let drag = self.interaction.dragging_control.take()?;
        let node = self.nodes.get_mut(&drag.node_id)?;
        match drag.kind {
            ControlDragKind::RangeLower | ControlDragKind::RangeUpper => {
                let raw = node.label.as_deref().unwrap_or("0.0..1.0");
                let (mut lo, mut hi) = astra_widgets::RangeSlider::decode_fractions(raw);
                if drag.kind == ControlDragKind::RangeLower {
                    lo = (drag.start_val as f32).clamp(0.0, hi);
                } else {
                    hi = (drag.start_val as f32).clamp(lo, 1.0);
                }
                node.label = Some(format!("{lo:.4}..{hi:.4}").into());
            }
            ControlDragKind::Knob => {
                node.label = Some(format!("{:.4}", drag.start_val.clamp(0.0, 1.0)).into());
            }
            ControlDragKind::DragValue => {
                let (_, mn, mx, speed, suf) =
                    astra_widgets::DragValue::decode_label(node.label.as_deref().unwrap_or("0"));
                node.label = Some(
                    format!("{}\x1f{mn}\x1f{mx}\x1f{speed}\x1f{suf}", drag.start_val).into(),
                );
            }
        }
        if let Some(cs) = astra_widgets::ControlState::from_node_parts(
            &node.kind,
            node.label.as_deref().unwrap_or(""),
            node.modifiers.selected,
        ) {
            self.control_states.insert(drag.node_id, cs);
        }
        self.render.mark_paint_dirty(drag.node_id);
        Some(EventOutcome {
            action: None,
            needs_redraw: true,
            handled: true,
        })
    }

    /// Applies control-specific primary click selection/toggling on `node_id` at `(x, y)`.
    /// Returns the refined action identifier when the click updated control state.
    pub(crate) fn handle_control_pointer_click(
        &mut self,
        node_id: u64,
        x: f32,
        y: f32,
        base_action: Option<String>,
    ) -> Option<String> {
        let res = self.handle_control_pointer_click_inner(node_id, x, y, base_action);
        self.sync_control_state(node_id);
        res
    }

    fn handle_control_pointer_click_inner(
        &mut self,
        node_id: u64,
        x: f32,
        y: f32,
        base_action: Option<String>,
    ) -> Option<String> {
        let rect = self.layout.rect(node_id)?;
        let is_rtl = self.layout.effective_rtl(node_id);
        let node = self.nodes.get_mut(&node_id)?;
        if node.modifiers.enabled == Some(false) {
            return None;
        }
        match node.kind.as_str() {
            "SegmentedControl" => {
                let raw = node.label.as_deref().unwrap_or("");
                let (_, segments) = astra_widgets::SegmentedControl::decode_label(raw);
                if segments.is_empty() || rect.width <= 0.0 {
                    return base_action;
                }
                let inner_x = rect.x + 2.0;
                let inner_w = (rect.width - 4.0).max(1.0);
                let frac = ((x - inner_x) / inner_w).clamp(0.0, 0.9999);
                let logical_frac = if is_rtl { 1.0 - frac } else { frac };
                let idx = (logical_frac * segments.len() as f32) as usize;
                let idx = idx.min(segments.len() - 1);
                node.label = Some(format!("{idx}\x1f{}", segments.join("\x1f")).into());
                self.render.mark_paint_dirty(node_id);
                Some(indexed_action(base_action, "segmented", node_id, idx))
            }
            "TabRow" => {
                let raw = node.label.as_deref().unwrap_or("");
                let (_, tabs) = astra_widgets::TabRow::decode_label(raw);
                if tabs.is_empty() || rect.width <= 0.0 {
                    return base_action;
                }
                let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 0.9999);
                let logical_frac = if is_rtl { 1.0 - frac } else { frac };
                let idx = (logical_frac * tabs.len() as f32) as usize;
                let idx = idx.min(tabs.len() - 1);
                node.label = Some(format!("{idx}\x1f{}", tabs.join("\x1f")).into());
                self.render.mark_paint_dirty(node_id);
                Some(indexed_action(base_action, "tab", node_id, idx))
            }
            "RadioGroup" => {
                let raw = node.label.as_deref().unwrap_or("");
                let (_, options) = astra_widgets::RadioGroup::decode_label(raw);
                if options.is_empty() || rect.height <= 0.0 {
                    return base_action;
                }
                let frac = ((y - rect.y) / rect.height.max(1.0)).clamp(0.0, 0.9999);
                let idx = (frac * options.len() as f32) as usize;
                let idx = idx.min(options.len() - 1);
                node.label = Some(format!("{idx}\x1f{}", options.join("\x1f")).into());
                self.render.mark_paint_dirty(node_id);
                Some(indexed_action(base_action, "radio", node_id, idx))
            }
            "Chip" => {
                let next = !node.modifiers.selected.unwrap_or(false);
                node.modifiers.selected = Some(next);
                self.render.mark_paint_dirty(node_id);
                Some(base_action.unwrap_or_else(|| format!("chip:{node_id}")))
            }
            "Spinbox" => {
                let btn_w = (rect.height - 2.0).clamp(16.0, 26.0);
                let dir = if x < rect.x + btn_w {
                    -1.0
                } else if x > rect.x + rect.width - btn_w {
                    1.0
                } else {
                    return base_action;
                };
                let (cur, mn, mx, step) =
                    astra_widgets::Spinbox::decode_label(node.label.as_deref().unwrap_or("0"));
                let next = (cur + dir * step).clamp(mn, mx);
                node.label = Some(format!("{next}\x1f{mn}\x1f{mx}\x1f{step}").into());
                self.render.mark_paint_dirty(node_id);
                let formatted = astra_widgets::Spinbox::format_value(next);
                Some(format!(
                    "{}:{formatted}",
                    base_action.unwrap_or_else(|| format!("spinbox:{node_id}"))
                ))
            }
            "DropdownSelect" => {
                let (open, sel, placeholder, options) = astra_widgets::DropdownSelect::decode_label(
                    node.label.as_deref().unwrap_or(""),
                );
                if open && !options.is_empty() && y > rect.y + rect.height {
                    let row_h = (rect.height - 4.0).clamp(24.0, 30.0);
                    let menu_top = rect.y + rect.height + 8.0;
                    let idx = ((y - menu_top).max(0.0) / row_h) as usize;
                    let idx = idx.min(options.len().min(8) - 1);
                    node.label = Some(
                        format!("0\x1f{idx}\x1f{placeholder}\x1f{}", options.join("\x1f")).into(),
                    );
                    self.hit_targets
                        .set_target_rect(node_id, dropdown_hit_rect(rect, false, 0));
                    self.render.mark_paint_dirty(node_id);
                    return Some(indexed_action(base_action, "dropdown", node_id, idx));
                }
                let next_is_open = !open;
                let next_open = if next_is_open { "1" } else { "0" };
                let sel_s = sel.map_or_else(|| "-".to_owned(), |i| i.to_string());
                let option_count = options.len();
                node.label = Some(
                    format!("{next_open}\x1f{sel_s}\x1f{placeholder}\x1f{}", options.join("\x1f"))
                        .into(),
                );
                self.hit_targets.set_target_rect(
                    node_id,
                    dropdown_hit_rect(rect, next_is_open, option_count),
                );
                self.render.mark_paint_dirty(node_id);
                Some(base_action.unwrap_or_else(|| {
                    format!(
                        "dropdown:{node_id}:{}",
                        if open { "close" } else { "open" }
                    )
                }))
            }
            "RangeSlider" => {
                let raw = node.label.as_deref().unwrap_or("0.0..1.0");
                let (mut lo, mut hi) = astra_widgets::RangeSlider::decode_fractions(raw);
                let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                let target = if is_rtl { 1.0 - frac } else { frac };
                if (target - lo).abs() <= (target - hi).abs() {
                    lo = target.min(hi);
                } else {
                    hi = target.max(lo);
                }
                node.label = Some(format!("{lo:.4}..{hi:.4}").into());
                self.render.mark_paint_dirty(node_id);
                Some(format!(
                    "{}:{lo:.2}..{hi:.2}",
                    base_action.unwrap_or_else(|| format!("range:{node_id}"))
                ))
            }
            _ => base_action,
        }
    }

    /// Handles roving keyboard navigation (`Arrow*`, `Home`, `End`, `Enter`/`Space`) for
    /// focused native controls.
    pub(crate) fn handle_control_key_down(
        &mut self,
        node_id: u64,
        key: &str,
    ) -> Option<EventOutcome> {
        let out = self.handle_control_key_down_inner(node_id, key);
        if out.is_some() {
            self.sync_control_state(node_id);
        }
        out
    }

    fn handle_control_key_down_inner(
        &mut self,
        node_id: u64,
        key: &str,
    ) -> Option<EventOutcome> {
        let is_rtl = self.layout.effective_rtl(node_id);
        let node = self.nodes.get_mut(&node_id)?;
        if node.modifiers.enabled == Some(false) {
            return None;
        }
        let base_action = node.modifiers.on_click.clone();
        match node.kind.as_str() {
            "SegmentedControl" => {
                let raw = node.label.as_deref().unwrap_or("");
                let (cur, segments) = astra_widgets::SegmentedControl::decode_label(raw);
                let next = step_horizontal_index(key, cur, segments.len(), is_rtl)?;
                node.label = Some(format!("{next}\x1f{}", segments.join("\x1f")).into());
                self.render.mark_paint_dirty(node_id);
                Some(EventOutcome {
                    action: Some(indexed_action(base_action, "segmented", node_id, next)),
                    needs_redraw: true,
                    handled: true,
                })
            }
            "TabRow" => {
                let raw = node.label.as_deref().unwrap_or("");
                let (cur, tabs) = astra_widgets::TabRow::decode_label(raw);
                let next = step_horizontal_index(key, cur, tabs.len(), is_rtl)?;
                node.label = Some(format!("{next}\x1f{}", tabs.join("\x1f")).into());
                self.render.mark_paint_dirty(node_id);
                Some(EventOutcome {
                    action: Some(indexed_action(base_action, "tab", node_id, next)),
                    needs_redraw: true,
                    handled: true,
                })
            }
            "RadioGroup" => {
                let raw = node.label.as_deref().unwrap_or("");
                let (cur_opt, options) = astra_widgets::RadioGroup::decode_label(raw);
                let cur = cur_opt.unwrap_or(0);
                let next = step_vertical_index(key, cur, options.len())?;
                node.label = Some(format!("{next}\x1f{}", options.join("\x1f")).into());
                self.render.mark_paint_dirty(node_id);
                Some(EventOutcome {
                    action: Some(indexed_action(base_action, "radio", node_id, next)),
                    needs_redraw: true,
                    handled: true,
                })
            }
            "Chip" if key.eq_ignore_ascii_case("Enter") || key == " " || key.eq_ignore_ascii_case("Space") => {
                let next = !node.modifiers.selected.unwrap_or(false);
                node.modifiers.selected = Some(next);
                self.render.mark_paint_dirty(node_id);
                Some(EventOutcome {
                    action: Some(base_action.unwrap_or_else(|| format!("chip:{node_id}"))),
                    needs_redraw: true,
                    handled: true,
                })
            }
            "Spinbox" => {
                let (cur, mn, mx, step) =
                    astra_widgets::Spinbox::decode_label(node.label.as_deref().unwrap_or("0"));
                let next = match key {
                    "ArrowUp" | "ArrowRight" => (cur + step).clamp(mn, mx),
                    "ArrowDown" | "ArrowLeft" => (cur - step).clamp(mn, mx),
                    "Home" if mn.is_finite() => mn,
                    "End" if mx.is_finite() => mx,
                    _ => return None,
                };
                node.label = Some(format!("{next}\x1f{mn}\x1f{mx}\x1f{step}").into());
                self.render.mark_paint_dirty(node_id);
                let formatted = astra_widgets::Spinbox::format_value(next);
                Some(EventOutcome {
                    action: Some(format!(
                        "{}:{formatted}",
                        base_action.unwrap_or_else(|| format!("spinbox:{node_id}"))
                    )),
                    needs_redraw: true,
                    handled: true,
                })
            }
            "Knob" => {
                let cur = node
                    .label
                    .as_deref()
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(0.5);
                let next = match key {
                    "ArrowUp" | "ArrowRight" => (cur + 0.05).clamp(0.0, 1.0),
                    "ArrowDown" | "ArrowLeft" => (cur - 0.05).clamp(0.0, 1.0),
                    "Home" => 0.0,
                    "End" => 1.0,
                    _ => return None,
                };
                node.label = Some(format!("{next:.4}").into());
                self.render.mark_paint_dirty(node_id);
                Some(EventOutcome {
                    action: Some(format!(
                        "{}:{next:.2}",
                        base_action.unwrap_or_else(|| format!("knob:{node_id}"))
                    )),
                    needs_redraw: true,
                    handled: true,
                })
            }
            "DragValue" => {
                let (cur, mn, mx, speed, suf) =
                    astra_widgets::DragValue::decode_label(node.label.as_deref().unwrap_or("0"));
                let next = match key {
                    "ArrowUp" | "ArrowRight" => (cur + speed).clamp(mn, mx),
                    "ArrowDown" | "ArrowLeft" => (cur - speed).clamp(mn, mx),
                    "Home" if mn.is_finite() => mn,
                    "End" if mx.is_finite() => mx,
                    _ => return None,
                };
                node.label = Some(format!("{next}\x1f{mn}\x1f{mx}\x1f{speed}\x1f{suf}").into());
                self.render.mark_paint_dirty(node_id);
                let formatted = format_num(next);
                Some(EventOutcome {
                    action: Some(format!(
                        "{}:{formatted}",
                        base_action.unwrap_or_else(|| format!("drag_value:{node_id}"))
                    )),
                    needs_redraw: true,
                    handled: true,
                })
            }
            "DropdownSelect" => {
                let (open, sel, placeholder, options) = astra_widgets::DropdownSelect::decode_label(
                    node.label.as_deref().unwrap_or(""),
                );
                if options.is_empty() {
                    return None;
                }
                let (next_open, next_sel) = match key {
                    "ArrowDown" => (open, Some(sel.map_or(0, |i| (i + 1) % options.len()))),
                    "ArrowUp" => (
                        open,
                        Some(sel.map_or(options.len() - 1, |i| (i + options.len() - 1) % options.len())),
                    ),
                    "Escape" => (false, sel),
                    "Enter" | " " | "Space" => (!open, sel),
                    _ => return None,
                };
                let open_s = if next_open { "1" } else { "0" };
                let sel_s = next_sel.map_or_else(|| "-".to_owned(), |i| i.to_string());
                let option_count = options.len();
                node.label = Some(
                    format!("{open_s}\x1f{sel_s}\x1f{placeholder}\x1f{}", options.join("\x1f")).into(),
                );
                if let Some(rect) = self.layout.rect(node_id) {
                    self.hit_targets
                        .set_target_rect(node_id, dropdown_hit_rect(rect, next_open, option_count));
                }
                self.render.mark_paint_dirty(node_id);
                Some(EventOutcome {
                    action: Some(format!(
                        "{}:{}",
                        base_action.unwrap_or_else(|| format!("dropdown:{node_id}")),
                        sel_s
                    )),
                    needs_redraw: true,
                    handled: true,
                })
            }
            "RangeSlider" => {
                let raw = node.label.as_deref().unwrap_or("0.0..1.0");
                let (mut lo, hi) = astra_widgets::RangeSlider::decode_fractions(raw);
                match key {
                    "ArrowRight" => lo = (lo + 0.05).min(hi),
                    "ArrowLeft" => lo = (lo - 0.05).max(0.0),
                    "Home" => lo = 0.0,
                    "End" => lo = hi,
                    _ => return None,
                }
                node.label = Some(format!("{lo:.4}..{hi:.4}").into());
                self.render.mark_paint_dirty(node_id);
                Some(EventOutcome {
                    action: Some(format!(
                        "{}:{lo:.2}..{hi:.2}",
                        base_action.unwrap_or_else(|| format!("range:{node_id}"))
                    )),
                    needs_redraw: true,
                    handled: true,
                })
            }
            _ => None,
        }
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

fn format_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{:.0}", v.round())
    } else {
        format!("{v:.2}")
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{KeyMods, UiEvent};
    use crate::{Constraints, StyleSheet, ThemeTokens};
    use crate::ui_widgets::extra_ui::filter_chip;
    use astra_widgets::{RadioGroup, SegmentedControl, TabItem, TabRow, VStack, View};

    #[test]
    fn segmented_radio_tab_and_chip_respond_to_clicks_and_keyboard() {
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let mut next_id = 1;
        let tree = VStack::new(8.0)
            .push(SegmentedControl::new(
                vec!["Day".into(), "Week".into(), "Month".into()],
                0,
            ))
            .push(RadioGroup::new(
                vec!["Alpha".into(), "Beta".into(), "Gamma".into()],
                Some(0),
            ))
            .push(TabRow::new(
                vec![TabItem::new("a", "Overview"), TabItem::new("b", "Logs")],
                0,
            ))
            .push(filter_chip("Active", false));
        app.mount_view_node(
            tree.into_node(&mut next_id),
            Constraints {
                max_width: 400.0,
                max_height: 400.0,
            },
        );

        let ids: Vec<(u64, String)> = app
            .nodes
            .iter()
            .map(|(id, n)| (*id, n.kind.to_string()))
            .collect();
        let find = |kind: &str| ids.iter().find(|(_, k)| k == kind).unwrap().0;

        let seg_id = find("SegmentedControl");
        let seg_r = app.layout.rect(seg_id).unwrap();
        // Click rightmost segment ("Month", index 2)
        let out = app.dispatch_event(UiEvent::PointerDown {
            x: seg_r.x + seg_r.width * 0.85,
            y: seg_r.y + seg_r.height * 0.5,
        });
        assert_eq!(out.action.as_deref(), Some(format!("segmented:{seg_id}:2").as_str()));
        let (sel, _) = SegmentedControl::decode_label(app.nodes.get(&seg_id).unwrap().label.as_deref().unwrap());
        assert_eq!(sel, 2);
        // ArrowRight wraps from 2 -> 0
        let kout = app.dispatch_event(UiEvent::KeyDown {
            key: "ArrowRight".into(),
            mods: KeyMods::default(),
        });
        assert_eq!(kout.action.as_deref(), Some(format!("segmented:{seg_id}:0").as_str()));

        let radio_id = find("RadioGroup");
        let radio_r = app.layout.rect(radio_id).unwrap();
        let rout = app.dispatch_event(UiEvent::PointerDown {
            x: radio_r.x + 20.0,
            y: radio_r.y + radio_r.height * 0.85,
        });
        assert_eq!(rout.action.as_deref(), Some(format!("radio:{radio_id}:2").as_str()));
        let kout = app.dispatch_event(UiEvent::KeyDown {
            key: "ArrowUp".into(),
            mods: KeyMods::default(),
        });
        assert_eq!(kout.action.as_deref(), Some(format!("radio:{radio_id}:1").as_str()));

        let tab_id = find("TabRow");
        let tab_r = app.layout.rect(tab_id).unwrap();
        let tout = app.dispatch_event(UiEvent::PointerDown {
            x: tab_r.x + tab_r.width * 0.75,
            y: tab_r.y + tab_r.height * 0.5,
        });
        assert_eq!(tout.action.as_deref(), Some(format!("tab:{tab_id}:1").as_str()));

        let chip_id = find("Chip");
        let chip_r = app.layout.rect(chip_id).unwrap();
        app.dispatch_event(UiEvent::PointerDown {
            x: chip_r.x + chip_r.width * 0.5,
            y: chip_r.y + chip_r.height * 0.5,
        });
        assert_eq!(app.nodes.get(&chip_id).unwrap().modifiers.selected, Some(true));
        app.dispatch_event(UiEvent::KeyDown {
            key: "Space".into(),
            mods: KeyMods::default(),
        });
        assert_eq!(app.nodes.get(&chip_id).unwrap().modifiers.selected, Some(false));
    }

    #[test]
    fn spinbox_knob_drag_value_and_range_slider_update_state_and_cursors() {
        use crate::ui_widgets::extra_ui::{drag_value, knob, range_slider, spinbox};
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let mut next_id = 1;
        let tree = VStack::new(8.0)
            .push(spinbox(10.0, 0.0, 20.0, 1.0))
            .push(knob(50.0, 0.0, 100.0))
            .push(drag_value(4.0, 0.0, 10.0, 1.0))
            .push(range_slider(0.2, 0.8, 0.0, 1.0));
        app.mount_view_node(
            tree.into_node(&mut next_id),
            Constraints {
                max_width: 400.0,
                max_height: 400.0,
            },
        );
        let ids: Vec<(u64, String)> = app
            .nodes
            .iter()
            .map(|(id, n)| (*id, n.kind.to_string()))
            .collect();
        let find = |kind: &str| ids.iter().find(|(_, k)| k == kind).unwrap().0;

        let spin_id = find("Spinbox");
        let sr = app.layout.rect(spin_id).unwrap();
        assert_eq!(app.cursor_at(sr.x + 5.0, sr.y + 5.0), Some("pointer"));
        let out = app.dispatch_event(UiEvent::PointerDown {
            x: sr.x + sr.width - 4.0,
            y: sr.y + sr.height * 0.5,
        });
        assert_eq!(out.action.as_deref(), Some(format!("spinbox:{spin_id}:11").as_str()));
        app.dispatch_event(UiEvent::KeyDown {
            key: "ArrowDown".into(),
            mods: KeyMods::default(),
        });
        let (sv, _, _, _) = astra_widgets::Spinbox::decode_label(
            app.nodes.get(&spin_id).unwrap().label.as_deref().unwrap(),
        );
        assert_eq!(astra_widgets::Spinbox::format_value(sv), "10");
        app.dispatch_event(UiEvent::KeyDown {
            key: "End".into(),
            mods: KeyMods::default(),
        });
        let (sv_max, _, _, _) = astra_widgets::Spinbox::decode_label(
            app.nodes.get(&spin_id).unwrap().label.as_deref().unwrap(),
        );
        assert_eq!(astra_widgets::Spinbox::format_value(sv_max), "20");

        let knob_id = find("Knob");
        let kr = app.layout.rect(knob_id).unwrap();
        assert_eq!(app.cursor_at(kr.x + 10.0, kr.y + 10.0), Some("grab"));
        app.dispatch_event(UiEvent::PointerDown {
            x: kr.x + kr.width * 0.5,
            y: kr.y + kr.height * 0.5,
        });
        let kout = app.dispatch_event(UiEvent::KeyDown {
            key: "ArrowUp".into(),
            mods: KeyMods::default(),
        });
        assert_eq!(kout.action.as_deref(), Some(format!("knob:{knob_id}:0.55").as_str()));

        let range_id = find("RangeSlider");
        let rr = app.layout.rect(range_id).unwrap();
        let rout = app.dispatch_event(UiEvent::PointerDown {
            x: rr.x + rr.width * 0.1,
            y: rr.y + rr.height * 0.5,
        });
        assert_eq!(rout.action.as_deref(), Some(format!("range:{range_id}:0.10..0.80").as_str()));
    }

    #[test]
    fn drag_scrubbing_updates_range_slider_knob_and_drag_value() {
        use crate::ui_widgets::extra_ui::{drag_value, knob, range_slider};
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let mut next_id = 1;
        let tree = VStack::new(8.0)
            .push(range_slider(0.2, 0.8, 0.0, 1.0))
            .push(knob(50.0, 0.0, 100.0))
            .push(drag_value(10.0, 0.0, 100.0, 1.0));
        app.mount_view_node(
            tree.into_node(&mut next_id),
            Constraints {
                max_width: 400.0,
                max_height: 400.0,
            },
        );
        let ids: Vec<(u64, String)> = app
            .nodes
            .iter()
            .map(|(id, n)| (*id, n.kind.to_string()))
            .collect();
        let find = |kind: &str| ids.iter().find(|(_, k)| k == kind).unwrap().0;

        // Scrub Knob upward by 40px -> +0.20 (0.50 -> 0.70)
        let knob_id = find("Knob");
        let kr = app.layout.rect(knob_id).unwrap();
        let cy = kr.y + kr.height * 0.5;
        app.dispatch_event(UiEvent::PointerDown {
            x: kr.x + kr.width * 0.5,
            y: cy,
        });
        let mv = app.dispatch_event(UiEvent::PointerMove {
            x: kr.x + kr.width * 0.5,
            y: cy - 40.0,
        });
        assert_eq!(mv.action.as_deref(), Some(format!("knob:{knob_id}:0.70").as_str()));
        app.dispatch_event(UiEvent::PointerUp);

        // Scrub DragValue right by 20px -> +5 (speed 1.0 * 0.25 = 0.25/px)
        let dv_id = find("DragValue");
        let dr = app.layout.rect(dv_id).unwrap();
        app.dispatch_event(UiEvent::PointerDown {
            x: dr.x + dr.width * 0.5,
            y: dr.y + dr.height * 0.5,
        });
        let mv = app.dispatch_event(UiEvent::PointerMove {
            x: dr.x + dr.width * 0.5 + 20.0,
            y: dr.y + dr.height * 0.5,
        });
        assert_eq!(mv.action.as_deref(), Some(format!("drag_value:{dv_id}:15").as_str()));
        app.dispatch_event(UiEvent::PointerUp);

        // Drag RangeSlider upper thumb from 0.8 to ~0.9
        let rs_id = find("RangeSlider");
        let rr = app.layout.rect(rs_id).unwrap();
        app.dispatch_event(UiEvent::PointerDown {
            x: rr.x + rr.width * 0.8,
            y: rr.y + rr.height * 0.5,
        });
        let mv = app.dispatch_event(UiEvent::PointerMove {
            x: rr.x + rr.width * 0.9,
            y: rr.y + rr.height * 0.5,
        });
        assert_eq!(mv.action.as_deref(), Some(format!("range:{rs_id}:0.20..0.90").as_str()));
        app.dispatch_event(UiEvent::PointerUp);

        // Escape cancels an active Knob drag and restores the pre-drag value (0.70).
        app.dispatch_event(UiEvent::PointerDown {
            x: kr.x + kr.width * 0.5,
            y: cy,
        });
        app.dispatch_event(UiEvent::PointerMove {
            x: kr.x + kr.width * 0.5,
            y: cy - 60.0,
        });
        assert_eq!(
            app.nodes.get(&knob_id).unwrap().label.as_deref(),
            Some("1.0000")
        );
        let esc = app.dispatch_event(UiEvent::KeyDown {
            key: "Escape".into(),
            mods: KeyMods::default(),
        });
        assert!(esc.handled && esc.needs_redraw);
        assert_eq!(
            app.nodes.get(&knob_id).unwrap().label.as_deref(),
            Some("0.7000")
        );
    }

    #[test]
    fn dropdown_select_opens_picks_option_from_popup_and_closes() {
        use crate::ui_widgets::extra_ui::dropdown_select;
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let mut next_id = 1;
        let tree = VStack::new(8.0).push(dropdown_select(["Low", "Medium", "High"], Some(0), "Level"));
        app.mount_view_node(
            tree.into_node(&mut next_id),
            Constraints {
                max_width: 400.0,
                max_height: 400.0,
            },
        );
        let dd_id = *app
            .nodes
            .iter()
            .find(|(_, n)| n.kind == "DropdownSelect")
            .unwrap()
            .0;
        let dr = app.layout.rect(dd_id).unwrap();

        // Click trigger to open popup.
        let open_out = app.dispatch_event(UiEvent::PointerDown {
            x: dr.x + dr.width * 0.5,
            y: dr.y + dr.height * 0.5,
        });
        assert_eq!(
            open_out.action.as_deref(),
            Some(format!("dropdown:{dd_id}:open").as_str())
        );

        // Verify clicking option 2 ("High") inside the open popup selects index 2 and closes it.
        let row_h = (dr.height - 4.0).clamp(24.0, 30.0);
        let opt2_y = dr.y + dr.height + 8.0 + row_h * 2.5;
        let pick_out = app.dispatch_event(UiEvent::PointerDown {
            x: dr.x + dr.width * 0.5,
            y: opt2_y,
        });
        assert_eq!(
            pick_out.action.as_deref(),
            Some(format!("dropdown:{dd_id}:2").as_str())
        );
        let (open, sel, _, _) = astra_widgets::DropdownSelect::decode_label(
            app.nodes.get(&dd_id).unwrap().label.as_deref().unwrap(),
        );
        assert!(!open);
        assert_eq!(sel, Some(2));
    }
}
