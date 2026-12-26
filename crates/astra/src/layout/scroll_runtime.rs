//! Scroll coordinates, lazy-list slot placement, controller sync, and accessibility scroll actions.
use crate::events::EventOutcome;
use crate::lazy::LazyMeta;
use crate::scroll::{is_scroll_kind, ScrollSpec};
use crate::scroll_geometry::collect_rects;
use crate::AstraApp;
use astra_platform::AccessibilityAction;
use astra_widgets::{LazyListController, ScrollAxis, ScrollState2D, ViewNode};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct PendingLazyOffset {
    pub id: u64,
    pub scroll_id: Option<String>,
    pub axis: ScrollAxis,
    pub offset: f32,
}

/// Strips transient `|@offset` suffixes from incoming `LazyColumn`/`LazyRow` labels so retained
/// nodes stay canonical across frames, returning programmatic offsets to apply to `scroll_states`.
pub(crate) fn extract_lazy_pending_offsets(node: &mut ViewNode) -> Vec<PendingLazyOffset> {
    let mut out = Vec::new();
    collect_pending_offsets(node, &mut out);
    out
}

fn collect_pending_offsets(node: &mut ViewNode, out: &mut Vec<PendingLazyOffset>) {
    if matches!(
        node.typed_kind(),
        astra_widgets::WidgetKind::LazyColumn | astra_widgets::WidgetKind::LazyRow
    ) {
        if let Some(raw) = node.label.as_deref() {
            let (pending, stripped) = LazyMeta::strip_pending_offset(raw);
            if let Some(offset) = pending {
                let axis = if node.typed_kind() == astra_widgets::WidgetKind::LazyRow {
                    ScrollAxis::Horizontal
                } else {
                    ScrollAxis::Vertical
                };
                out.push(PendingLazyOffset {
                    id: node.id.0,
                    scroll_id: node.modifiers.scroll_id.clone(),
                    axis,
                    offset,
                });
                node.label = Some(stripped.into());
            }
        }
    }
    for child in &mut node.children {
        collect_pending_offsets(child, out);
    }
}

impl AstraApp {
    /// Returns the retained variable-extent cache for a named `LazyColumn` or `LazyRow`.
    #[must_use]
    pub fn extent_cache(&self, scroll_id: &str) -> Option<&astra_widgets::ExtentCache> {
        let node = self
            .nodes
            .values()
            .find(|node| node.modifiers.scroll_id.as_deref() == Some(scroll_id))?;
        self.extent_caches.get(&node.id.0)
    }

    /// Returns a mutable retained variable-extent cache for a named `LazyColumn` or `LazyRow`.
    pub fn extent_cache_mut(&mut self, scroll_id: &str) -> Option<&mut astra_widgets::ExtentCache> {
        let id = self
            .nodes
            .values()
            .find(|node| node.modifiers.scroll_id.as_deref() == Some(scroll_id))?
            .id
            .0;
        self.extent_caches.get_mut(&id)
    }
    /// Keep offsets for a stable named pane while navigation temporarily removes it.
    /// Call once per name. Resetting the app releases all retained positions.
    pub fn retain_scroll(&mut self, name: impl Into<String>) {
        self.retained_scrolls.entry(name.into()).or_default();
    }

    /// Release axis locks even when the pointer leaves this host during a gesture.
    pub fn end_scroll_gesture(&mut self) {
        self.scroll_gesture = false;
        for state in self.scroll_states.values_mut() {
            state.end_gesture();
        }
    }

    /// Returns `(offset_x, offset_y)` for a named scroll container, or `(0.0, 0.0)` if absent.
    #[must_use]
    pub fn scroll_offset(&self, name: &str) -> (f32, f32) {
        if let Some(state) = self.scroll_state(name) {
            return (state.offset_x, state.offset_y);
        }
        self.retained_scrolls
            .get(name)
            .copied()
            .unwrap_or((0.0, 0.0))
    }

    /// Sets `(offset_x, offset_y)` for a named scroll container (clamped to its bounds).
    pub fn set_scroll_offset(&mut self, name: &str, x: f32, y: f32) -> bool {
        let Some((id, spec)) = self
            .nodes
            .values()
            .find(|node| node.modifiers.scroll_id.as_deref() == Some(name))
            .and_then(|node| {
                let spec = node.label.as_deref().and_then(ScrollSpec::decode)?;
                Some((node.id.0, spec))
            })
        else {
            if let Some(retained) = self.retained_scrolls.get_mut(name) {
                *retained = (x.max(0.0), y.max(0.0));
                return true;
            }
            return false;
        };
        let state = self.scroll_states.entry(id).or_default();
        let prev = (state.offset_x, state.offset_y);
        state.offset_x = x.max(0.0);
        state.offset_y = y.max(0.0);
        state.scroll_by(0., 0., spec.viewport_size(), spec.content_size());
        if let Some(retained) = self.retained_scrolls.get_mut(name) {
            *retained = (state.offset_x, state.offset_y);
        }
        if (state.offset_x - prev.0).abs() > f32::EPSILON
            || (state.offset_y - prev.1).abs() > f32::EPSILON
        {
            self.scroll_dirty = true;
            self.render.mark_paint_dirty(id);
            return true;
        }
        false
    }

    /// Syncs the live host scroll offset for `controller.scroll_id` back into `controller`.
    pub fn sync_lazy_controller(&self, controller: &mut LazyListController) {
        let Some(node) = self.nodes.values().find(|node| {
            node.modifiers.scroll_id.as_deref() == Some(controller.scroll_id.as_str())
        }) else {
            return;
        };
        let Some(state) = self.scroll_states.get(&node.id.0) else {
            return;
        };
        let offset = if node.typed_kind() == astra_widgets::WidgetKind::LazyRow {
            state.offset_x
        } else {
            state.offset_y
        };
        if let Some(spec) = node.label.as_deref().and_then(ScrollSpec::decode) {
            controller.sync_external_offset_with_bounds(offset, spec.max_scroll());
        } else {
            controller.sync_external_offset(offset);
        }
    }

    pub(crate) fn apply_lazy_pending_offsets(&mut self, offsets: Vec<PendingLazyOffset>) {
        for item in offsets {
            let target = self.resolve_lazy_target(&item);
            let Some((id, spec)) = target else {
                continue;
            };
            let state = self.scroll_states.entry(id).or_default();
            let clamped = item.offset.max(0.0);
            match item.axis {
                ScrollAxis::Horizontal => state.offset_x = clamped,
                ScrollAxis::Vertical => state.offset_y = clamped,
            }
            if let Some(spec) = spec {
                state.scroll_by(0., 0., spec.viewport_size(), spec.content_size());
            }
            if let Some(name) = &item.scroll_id {
                if let Some(retained) = self.retained_scrolls.get_mut(name) {
                    *retained = (state.offset_x, state.offset_y);
                }
            }
            self.scroll_dirty = true;
            self.render.mark_paint_dirty(id);
        }
    }

    fn resolve_lazy_target(&self, item: &PendingLazyOffset) -> Option<(u64, Option<ScrollSpec>)> {
        let node = self.nodes.get(&item.id).or_else(|| {
            let name = item.scroll_id.as_deref()?;
            self.nodes
                .values()
                .find(|n| n.modifiers.scroll_id.as_deref() == Some(name))
        })?;
        let spec = node.label.as_deref().and_then(ScrollSpec::decode);
        Some((node.id.0, spec))
    }

    /// Executes an assistive-technology [`AccessibilityAction`] against `node_id`,
    /// including scrolling virtualized lists to offscreen indices.
    pub fn dispatch_accessibility_action(
        &mut self,
        node_id: u64,
        action: AccessibilityAction,
    ) -> EventOutcome {
        let Some(node) = self.nodes.get(&node_id).cloned() else {
            return EventOutcome::default();
        };
        match action {
            AccessibilityAction::Press => {
                let act = self.resolve_activation(node_id);
                EventOutcome {
                    handled: act.is_some(),
                    needs_redraw: act.is_some(),
                    action: act,
                }
            }
            AccessibilityAction::Focus => {
                let focusable = self
                    .hit_targets
                    .target_by_id(node_id)
                    .is_some_and(|t| t.focusable)
                    && self.node_enabled(node_id);
                if !focusable {
                    return EventOutcome::default();
                }
                if let Some((prev, next)) = self.hit_targets.set_focus(Some(node_id)) {
                    self.mark_focus_change_dirty(prev, next);
                    return EventOutcome {
                        action: None,
                        needs_redraw: true,
                        handled: true,
                    };
                }
                EventOutcome {
                    action: None,
                    needs_redraw: false,
                    handled: true,
                }
            }
            AccessibilityAction::ScrollForward | AccessibilityAction::ScrollBackward => {
                let Some(spec) = node.label.as_deref().and_then(ScrollSpec::decode) else {
                    return EventOutcome::default();
                };
                let step = match spec.axis {
                    ScrollAxis::Horizontal => spec.viewport_w.max(spec.item_extent.max(1.0)),
                    ScrollAxis::Vertical => spec.viewport_h.max(spec.item_extent.max(1.0)),
                };
                let delta = if matches!(action, AccessibilityAction::ScrollForward) {
                    step
                } else {
                    -step
                };
                let changed = self.scroll_node_by(node_id, spec, delta);
                EventOutcome {
                    action: None,
                    needs_redraw: changed,
                    handled: true,
                }
            }
            AccessibilityAction::ScrollToIndex(index) => {
                let Some(spec) = node.label.as_deref().and_then(ScrollSpec::decode) else {
                    return EventOutcome::default();
                };
                if spec.total_items == 0 || spec.item_extent <= 0.0 {
                    return EventOutcome::default();
                }
                let stride = spec.item_extent.max(1.0) + node.spacing.max(0.0);
                let target = index.min(spec.total_items - 1) as f32 * stride;
                let state = self.scroll_states.entry(node_id).or_default();
                let prev = (state.offset_x, state.offset_y);
                match spec.axis {
                    ScrollAxis::Horizontal => state.offset_x = target,
                    ScrollAxis::Vertical => state.offset_y = target,
                }
                state.scroll_by(0., 0., spec.viewport_size(), spec.content_size());
                let changed = (state.offset_x - prev.0).abs() > f32::EPSILON
                    || (state.offset_y - prev.1).abs() > f32::EPSILON;
                if changed {
                    self.scroll_dirty = true;
                    self.render.mark_paint_dirty(node_id);
                }
                EventOutcome {
                    action: None,
                    needs_redraw: changed,
                    handled: true,
                }
            }
            AccessibilityAction::Increment | AccessibilityAction::Decrement => {
                if node.typed_kind() == astra_widgets::WidgetKind::SplitDivider {
                    let increment = matches!(action, AccessibilityAction::Increment);
                    let outcome = if self.is_dock_divider(node_id) {
                        self.dock_divider_accessibility(node_id, increment)
                    } else {
                        self.split_divider_accessibility(node_id, increment)
                    };
                    if let Some(outcome) = outcome {
                        return outcome;
                    }
                }
                EventOutcome::default()
            }
            AccessibilityAction::Dismiss => EventOutcome::default(),
        }
    }

    pub(crate) fn scroll_node_by(&mut self, node_id: u64, spec: ScrollSpec, delta: f32) -> bool {
        let default_physics = self.scroll_physics;
        let state = self
            .scroll_states
            .entry(node_id)
            .or_insert_with(|| ScrollState2D::new().with_physics(default_physics));
        let prev = state.visual_offset();
        match spec.axis {
            ScrollAxis::Horizontal => {
                state.scroll_by(delta, 0., spec.viewport_size(), spec.content_size())
            }
            ScrollAxis::Vertical => {
                state.scroll_by(0., delta, spec.viewport_size(), spec.content_size())
            }
        }
        let next = state.visual_offset();
        let changed = (next.0 - prev.0).abs() > f32::EPSILON
            || (next.1 - prev.1).abs() > f32::EPSILON;
        if changed {
            state.mark_activity(self.clock_secs);
            self.scroll_dirty = true;
            self.render.mark_paint_dirty(node_id);
        }
        changed
    }

    pub(crate) fn scroll_at_point(&mut self, x: f32, y: f32, dx: f32, dy: f32) -> bool {
        let Some(id) = self.hit_targets.scroll_target_at(x, y) else {
            return false;
        };
        let targets = &self.hit_targets;
        let chain = std::iter::successors(Some(id), |id| targets.scroll_parent(*id));
        let direction = chain
            .clone()
            .find_map(|id| self.scroll_states.get(&id)?.locked_axis())
            .unwrap_or(if dx.abs() >= dy.abs() {
                ScrollAxis::Horizontal
            } else {
                ScrollAxis::Vertical
            });
        let nodes = &self.nodes;
        let panes: Vec<(u64, ScrollSpec)> = chain
            .filter_map(|id| {
                let label = nodes.get(&id)?.label.as_deref()?;
                Some((id, ScrollSpec::decode(label)?))
            })
            .collect();
        // Prefer axis-matching ancestors first, then bubble to any remaining pane if at boundary.
        let has_nested_match =
            panes.len() > 1 && panes.iter().any(|(_, spec)| spec.axis == direction);
        for &(pane_id, spec) in &panes {
            if has_nested_match && spec.axis != direction {
                continue;
            }
            if self.try_scroll_pane(pane_id, spec, dx, dy) {
                return true;
            }
        }
        if has_nested_match {
            for &(pane_id, spec) in &panes {
                if spec.axis != direction && self.try_scroll_pane(pane_id, spec, dx, dy) {
                    return true;
                }
            }
        }
        false
    }

    fn try_scroll_pane(&mut self, id: u64, spec: ScrollSpec, dx: f32, dy: f32) -> bool {
        let default_physics = self.scroll_physics;
        let state = self
            .scroll_states
            .entry(id)
            .or_insert_with(|| ScrollState2D::new().with_physics(default_physics));
        let applied =
            state.scroll_axis_locked(dx, dy, spec.axis, spec.viewport_size(), spec.content_size());
        if applied.abs() > f32::EPSILON {
            state.mark_activity(self.clock_secs);
            self.scroll_dirty = true;
            self.render.mark_paint_dirty(id);
            return true;
        }
        false
    }

    pub(crate) fn take_named_scrolls(&mut self) -> BTreeMap<String, ScrollState2D> {
        let named: BTreeMap<_, _> = self
            .nodes
            .values()
            .filter_map(|node| {
                Some((
                    node.modifiers.scroll_id.clone()?,
                    self.scroll_states.get(&node.id.0).copied()?,
                ))
            })
            .collect();
        for (name, position) in &mut self.retained_scrolls {
            if let Some(state) = named.get(name) {
                *position = (state.offset_x, state.offset_y);
            }
        }
        self.scroll_states.clear();
        named
    }

    pub(crate) fn restore_named_scrolls(&mut self, previous: BTreeMap<String, ScrollState2D>) {
        let mut names = BTreeSet::new();
        for node in self
            .nodes
            .values()
            .filter(|node| is_scroll_kind(&node.kind))
        {
            if let Some(name) = &node.modifiers.scroll_id {
                if !names.insert(name) {
                    debug_assert!(false, "duplicate scroll_id: {name}");
                    continue;
                }
                if let Some(state) = previous.get(name) {
                    self.scroll_states.insert(node.id.0, *state);
                } else if let Some(&(x, y)) = self.retained_scrolls.get(name) {
                    let state = self.scroll_states.entry(node.id.0).or_default();
                    state.offset_x = x;
                    state.offset_y = y;
                }
            }
        }
    }

    /// Returns the retained offset for a uniquely named scroll container.
    pub fn scroll_state(&self, name: &str) -> Option<&ScrollState2D> {
        let node = self
            .nodes
            .values()
            .find(|node| node.modifiers.scroll_id.as_deref() == Some(name))?;
        self.scroll_states.get(&node.id.0)
    }

    /// Records each `ScrollView`'s laid-out content size in its scroll state, so clamping and
    /// the scrollbar cover every child even when the declared `content_h` is an estimate.
    /// Lazy lists keep their own extent bookkeeping and are skipped.
    pub(crate) fn measure_scroll_content(&mut self) {
        if !self.has_scroll_views {
            return;
        }
        let measured: Vec<(u64, (f32, f32))> = self
            .nodes
            .values()
            .filter(|node| node.typed_kind() == astra_widgets::WidgetKind::ScrollView)
            .filter_map(|node| {
                let frame = self.layout.rect(node.id.0)?;
                let (mut right, mut bottom) = (frame.x, frame.y);
                for child in &node.children {
                    extend_bounds(child.id.0, &self.nodes, &self.layout, &mut right, &mut bottom);
                }
                let pad = crate::reconcile::node_padding_for_dir(
                    node,
                    self.layout.effective_rtl(node.id.0),
                );
                Some((
                    node.id.0,
                    (right - frame.x + pad.right, bottom - frame.y + pad.bottom),
                ))
            })
            .collect();
        for (id, (w, h)) in measured {
            self.scroll_states
                .entry(id)
                .or_default()
                .set_measured_content(w, h);
        }
    }

    pub(crate) fn sync_scroll_geometry(&mut self, force_semantics: bool) {
        if self.has_scroll_views {
            for node in self
                .nodes
                .values()
                .filter(|node| is_scroll_kind(&node.kind))
            {
                if let Some(spec) = node.label.as_deref().and_then(ScrollSpec::decode) {
                    self.scroll_states.entry(node.id.0).or_default().scroll_by(
                        0.,
                        0.,
                        spec.viewport_size(),
                        spec.content_size(),
                    );
                }
            }
        }
        let Some(root) = self.widgets.root() else {
            return;
        };
        let mut rects = std::mem::take(&mut self.scratch_rects);
        rects.clear();
        let has_extents = !self.extent_caches.is_empty();
        let mut extents = if has_extents {
            self.extent_caches.clone()
        } else {
            BTreeMap::new()
        };
        collect_rects(
            root,
            &self.layout,
            &self.scroll_states,
            (0., 0.),
            &mut rects,
            if has_extents {
                Some(&mut extents)
            } else {
                None
            },
        );
        if has_extents {
            self.extent_caches = extents;
        }
        let mut changed = rects.len() != self.last_rects.len();
        for (id, rect) in rects.iter() {
            let prev = self.last_rects.get_val(id);
            if prev != Some(rect) {
                changed = true;
                self.render.update_bounds(id, rect);
                let next_bounds = rect_to_semantics_bounds(rect);
                if force_semantics || prev.map(rect_to_semantics_bounds) != Some(next_bounds) {
                    self.semantics.set_bounds(id, next_bounds);
                }
            } else if force_semantics {
                self.semantics
                    .set_bounds(id, rect_to_semantics_bounds(rect));
            }
        }
        if changed {
            self.hit_targets.rebuild_from_rects(root, &rects);
            std::mem::swap(&mut self.last_rects, &mut rects);
        }
        self.scratch_rects = rects;
    }
}

#[inline]
fn rect_to_semantics_bounds(rect: astra_render::Rect) -> [i32; 4] {
    [
        rect.x.round() as i32,
        rect.y.round() as i32,
        rect.width.round().max(0.0) as i32,
        rect.height.round().max(0.0) as i32,
    ]
}

/// Grows `(right, bottom)` to cover `node` and its descendants in layout space. A nested scroll
/// container counts only as its own frame: its children scroll inside it.
fn extend_bounds(
    id: u64,
    nodes: &crate::runtime::id_map::IdMap<ViewNode>,
    layout: &astra_style_layout::LayoutTree,
    right: &mut f32,
    bottom: &mut f32,
) {
    if let Some(rect) = layout.rect(id) {
        if rect.width.is_finite() && rect.height.is_finite() {
            *right = right.max(rect.x + rect.width);
            *bottom = bottom.max(rect.y + rect.height);
        }
    }
    let Some(node) = nodes.get(&id) else {
        return;
    };
    if is_scroll_kind(&node.kind) {
        return;
    }
    for child in &node.children {
        extend_bounds(child.id.0, nodes, layout, right, bottom);
    }
}
