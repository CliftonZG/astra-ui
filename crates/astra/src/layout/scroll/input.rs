//! Interactive overlay scrollbar hit-testing, thumb drag, track jump, hover/active states,
//! and auto-hide fade scheduling for [`crate::AstraApp`].

use crate::events::EventOutcome;
use crate::scroll::{is_scroll_kind, ScrollSpec};
use crate::AstraApp;
use astra_render::Rect;
use astra_widgets::{ScrollAxis, ScrollState2D, ScrollbarStyle, ScrollbarVisibility};

const MIN_HIT_THICKNESS: f32 = 12.0;

/// Active pointer capture for an interactive scrollbar thumb/track drag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScrollbarDrag {
    pub node_id: u64,
    pub axis: ScrollAxis,
    /// Pointer offset from the thumb's leading edge captured when the drag began.
    pub grab_offset: f32,
    /// Scroll offset before the drag started, restored on `Escape`.
    pub initial_offset: f32,
}

#[derive(Debug, Clone, Copy)]
struct ScrollbarHit {
    node_id: u64,
    axis: ScrollAxis,
    on_thumb: bool,
    thumb_origin: f32,
    thumb_len: f32,
    track_origin: f32,
    track_len: f32,
    viewport_len: f32,
    content_len: f32,
}

impl AstraApp {
    /// Updates the scrollbar style applied to scroll containers and marks them paint-dirty.
    pub fn set_scrollbar_style(&mut self, style: ScrollbarStyle) {
        if self.scrollbar_style == style {
            return;
        }
        self.scrollbar_style = style;
        let ids: Vec<u64> = self
            .nodes
            .values()
            .filter(|n| is_scroll_kind(&n.kind))
            .map(|n| n.id.0)
            .collect();
        for id in ids {
            self.render.mark_paint_dirty(id);
        }
    }

    /// Advances the internal monotonic clock (in seconds) for `WhenScrolling` scrollbar auto-hide
    /// fading. Marks only fading scroll containers paint-dirty and returns the delay until the
    /// next required wake (or `None` when completely settled for 0% idle CPU).
    pub fn advance_clock(&mut self, now_secs: f64) -> Option<f64> {
        if !now_secs.is_finite() {
            return self.next_scrollbar_wakeup_secs();
        }
        let prev_clock = self.clock_secs;
        self.clock_secs = now_secs;
        let dt_secs = (now_secs - prev_clock).clamp(0.0, 0.1) as f32;
        let style = self.scrollbar_style;
        let mut dirty = Vec::new();
        let mut next_wake: Option<f64> = None;
        let mut scroll_moved = false;
        for node in self.nodes.values().filter(|n| is_scroll_kind(&n.kind)) {
            let id = node.id.0;
            let mut node_dirty = false;
            if !self.scroll_gesture && dt_secs > 0.0 {
                if let (Some(spec), Some(state)) = (
                    node.label.as_deref().and_then(ScrollSpec::decode),
                    self.scroll_states.get_mut(&id),
                ) {
                    let active_motion = state.overscroll() != (0.0, 0.0)
                        || state.velocity_x != 0.0
                        || state.velocity_y != 0.0;
                    if active_motion {
                        let still_moving = state.tick_momentum(
                            dt_secs,
                            spec.viewport_size(),
                            spec.content_size(),
                        );
                        node_dirty = true;
                        scroll_moved = true;
                        if still_moving {
                            next_wake = Some(next_wake.map_or(1.0 / 120.0, |c| c.min(1.0 / 120.0)));
                        }
                    }
                }
            }
            let hovered = self.hovered_scrollbar == Some(id);
            let active = self.dragging_scrollbar.is_some_and(|d| d.node_id == id);
            let last = self
                .scroll_states
                .get(&id)
                .and_then(ScrollState2D::last_activity_secs);
            let prev_alpha = style.opacity_factor(last, prev_clock, hovered, active);
            let next_alpha = style.opacity_factor(last, now_secs, hovered, active);
            if node_dirty || (next_alpha - prev_alpha).abs() > 0.002 {
                dirty.push(id);
            }
            if let Some(delay) = style.next_wakeup_secs(last, now_secs, hovered, active) {
                next_wake = Some(next_wake.map_or(delay, |cur| cur.min(delay)));
            }
        }
        if scroll_moved {
            self.scroll_dirty = true;
        }
        for id in dirty {
            self.render.mark_paint_dirty(id);
        }
        next_wake
    }

    /// Returns the shortest delay (in seconds) until the event loop should next wake to advance
    /// a `WhenScrolling` scrollbar fade animation, or `None` when idle.
    #[must_use]
    pub fn next_scrollbar_wakeup_secs(&self) -> Option<f64> {
        let style = self.scrollbar_style;
        let mut next_wake: Option<f64> = None;
        for node in self.nodes.values().filter(|n| is_scroll_kind(&n.kind)) {
            let id = node.id.0;
            let hovered = self.hovered_scrollbar == Some(id);
            let active = self.dragging_scrollbar.is_some_and(|d| d.node_id == id);
            let last = self
                .scroll_states
                .get(&id)
                .and_then(ScrollState2D::last_activity_secs);
            if let Some(delay) = style.next_wakeup_secs(last, self.clock_secs, hovered, active) {
                next_wake = Some(next_wake.map_or(delay, |cur| cur.min(delay)));
            }
        }
        next_wake
    }

    /// Returns `true` while a scrollbar thumb drag is actively captured.
    #[must_use]
    pub fn is_dragging_scrollbar(&self) -> bool {
        self.dragging_scrollbar.is_some()
    }

    /// Returns the scroll container node id whose scrollbar is currently hovered, if any.
    #[must_use]
    pub fn hovered_scrollbar(&self) -> Option<u64> {
        self.hovered_scrollbar
    }

    pub(crate) fn update_scrollbar_hover(&mut self, x: f32, y: f32) -> bool {
        let next = self.hit_test_scrollbar(x, y).map(|hit| hit.node_id);
        if next == self.hovered_scrollbar {
            return false;
        }
        if let Some(prev_id) = self.hovered_scrollbar {
            self.render.mark_paint_dirty(prev_id);
        }
        if let Some(next_id) = next {
            self.render.mark_paint_dirty(next_id);
        }
        self.hovered_scrollbar = next;
        true
    }

    pub(crate) fn begin_scrollbar_drag(&mut self, x: f32, y: f32) -> Option<EventOutcome> {
        let hit = self.hit_test_scrollbar(x, y)?;
        let initial_offset = self
            .scroll_states
            .get(&hit.node_id)
            .map_or(0.0, |s| match hit.axis {
                ScrollAxis::Horizontal => s.offset_x,
                ScrollAxis::Vertical => s.offset_y,
            });
        let pointer_pos = match hit.axis {
            ScrollAxis::Horizontal => x,
            ScrollAxis::Vertical => y,
        };
        let grab_offset = if hit.on_thumb {
            (pointer_pos - hit.thumb_origin).clamp(0.0, hit.thumb_len)
        } else {
            let jumped = ScrollState2D::offset_from_thumb_drag(
                pointer_pos,
                hit.track_origin,
                hit.track_len,
                hit.thumb_len,
                hit.viewport_len,
                hit.content_len,
            );
            self.apply_scrollbar_offset(hit.node_id, hit.axis, jumped);
            hit.thumb_len * 0.5
        };
        let state = self.scroll_states.entry(hit.node_id).or_default();
        state.mark_activity(self.clock_secs);
        self.dragging_scrollbar = Some(ScrollbarDrag {
            node_id: hit.node_id,
            axis: hit.axis,
            grab_offset,
            initial_offset,
        });
        if self.hovered_scrollbar != Some(hit.node_id) {
            if let Some(prev) = self.hovered_scrollbar {
                self.render.mark_paint_dirty(prev);
            }
            self.hovered_scrollbar = Some(hit.node_id);
        }
        self.render.mark_paint_dirty(hit.node_id);
        Some(EventOutcome {
            action: None,
            needs_redraw: true,
            handled: true,
        })
    }

    pub(crate) fn drag_scrollbar(&mut self, x: f32, y: f32) -> bool {
        let Some(drag) = self.dragging_scrollbar else {
            return false;
        };
        let Some((rect, spec, is_rtl)) = self.scrollbar_geometry_for_node(drag.node_id) else {
            self.dragging_scrollbar = None;
            return false;
        };
        let state = self.scroll_states.get(&drag.node_id).copied().unwrap_or_default();
        let vp = (rect.x, rect.y, rect.width, rect.height);
        let style = self.scrollbar_style;
        let (track_origin, track_len, thumb_len, viewport_len, pointer_pos) = match drag.axis {
            ScrollAxis::Vertical => {
                let (_, ty, _, tl) = style.vertical_track_aligned(vp, true, true, is_rtl);
                let Some((_, _, _, rh)) = style.vertical_thumb_rect_aligned(
                    vp,
                    &state,
                    spec.content_extent,
                    true,
                    true,
                    is_rtl,
                ) else {
                    return false;
                };
                (ty, tl, rh, rect.height, y)
            }
            ScrollAxis::Horizontal => {
                let (tx, _, tl, _) = style.horizontal_track_for(vp, true, true);
                let Some((_, _, rw, _)) =
                    style.horizontal_thumb_rect_for(vp, &state, spec.content_extent, true, true)
                else {
                    return false;
                };
                (tx, tl, rw, rect.width, x)
            }
        };
        let max_scroll = (spec.content_extent - viewport_len).max(0.0);
        let usable = (track_len - thumb_len).max(0.0);
        let next_offset = if max_scroll > 0.0 && usable > 0.0 {
            let thumb_pos = (pointer_pos - drag.grab_offset - track_origin).clamp(0.0, usable);
            (thumb_pos / usable) * max_scroll
        } else {
            0.0
        };
        let changed = self.apply_scrollbar_offset(drag.node_id, drag.axis, next_offset);
        if let Some(st) = self.scroll_states.get_mut(&drag.node_id) {
            st.mark_activity(self.clock_secs);
        }
        changed
    }

    pub(crate) fn end_scrollbar_drag(&mut self) -> bool {
        let Some(drag) = self.dragging_scrollbar.take() else {
            return false;
        };
        self.render.mark_paint_dirty(drag.node_id);
        true
    }

    pub(crate) fn cancel_scrollbar_drag(&mut self) -> Option<EventOutcome> {
        let drag = self.dragging_scrollbar.take()?;
        self.apply_scrollbar_offset(drag.node_id, drag.axis, drag.initial_offset);
        self.render.mark_paint_dirty(drag.node_id);
        Some(EventOutcome {
            action: None,
            needs_redraw: true,
            handled: true,
        })
    }

    fn apply_scrollbar_offset(&mut self, node_id: u64, axis: ScrollAxis, offset: f32) -> bool {
        let Some(spec) = self
            .nodes
            .get(&node_id)
            .and_then(|n| n.label.as_deref())
            .and_then(ScrollSpec::decode)
        else {
            return false;
        };
        let scroll_name = self
            .nodes
            .get(&node_id)
            .and_then(|n| n.modifiers.scroll_id.clone());
        let state = self.scroll_states.entry(node_id).or_default();
        let prev = (state.offset_x, state.offset_y);
        match axis {
            ScrollAxis::Horizontal => state.offset_x = offset.max(0.0),
            ScrollAxis::Vertical => state.offset_y = offset.max(0.0),
        }
        state.scroll_by(0.0, 0.0, spec.viewport_size(), spec.content_size());
        state.mark_activity(self.clock_secs);
        let next = (state.offset_x, state.offset_y);
        if let Some(name) = scroll_name {
            if let Some(retained) = self.retained_scrolls.get_mut(&name) {
                *retained = next;
            }
        }
        let changed = (next.0 - prev.0).abs() > f32::EPSILON
            || (next.1 - prev.1).abs() > f32::EPSILON;
        if changed {
            self.scroll_dirty = true;
            self.render.mark_paint_dirty(node_id);
        }
        changed
    }

    fn scrollbar_geometry_for_node(&self, node_id: u64) -> Option<(Rect, ScrollSpec, bool)> {
        if self.scrollbar_style.visibility == ScrollbarVisibility::Never {
            return None;
        }
        let node = self.nodes.get(&node_id)?;
        if !is_scroll_kind(&node.kind) {
            return None;
        }
        let spec = node.label.as_deref().and_then(ScrollSpec::decode)?;
        let rect = self.last_rects.get(&node_id).copied()?;
        let viewport_len = match spec.axis {
            ScrollAxis::Horizontal => rect.width,
            ScrollAxis::Vertical => rect.height,
        };
        if spec.content_extent <= viewport_len || viewport_len <= 0.0 {
            return None;
        }
        let is_rtl = self.layout.effective_rtl(node_id);
        Some((rect, spec, is_rtl))
    }

    fn hit_test_scrollbar(&self, x: f32, y: f32) -> Option<ScrollbarHit> {
        let start = self.hit_targets.scroll_target_at(x, y)?;
        let targets = &self.hit_targets;
        for id in std::iter::successors(Some(start), |id| targets.scroll_parent(*id)) {
            if let Some(hit) = self.hit_test_single_scrollbar(id, x, y) {
                return Some(hit);
            }
        }
        None
    }

    fn hit_test_single_scrollbar(&self, node_id: u64, x: f32, y: f32) -> Option<ScrollbarHit> {
        let (rect, spec, is_rtl) = self.scrollbar_geometry_for_node(node_id)?;
        let state = self.scroll_states.get(&node_id).copied().unwrap_or_default();
        let style = self.scrollbar_style;
        let hovered = self.hovered_scrollbar == Some(node_id);
        let active = self.dragging_scrollbar.is_some_and(|d| d.node_id == node_id);
        let vp = (rect.x, rect.y, rect.width, rect.height);
        match spec.axis {
            ScrollAxis::Vertical => {
                let (tx, ty, tw, tl) = style.vertical_track_aligned(vp, hovered, active, is_rtl);
                let (_, ry, _, rh) = style.vertical_thumb_rect_aligned(
                    vp,
                    &state,
                    spec.content_extent,
                    hovered,
                    active,
                    is_rtl,
                )?;
                let hit_w = tw.max(style.hover_width).max(MIN_HIT_THICKNESS);
                let hit_x = if is_rtl {
                    rect.x
                } else {
                    (tx + tw - hit_w).max(rect.x)
                };
                let hit_right = if is_rtl {
                    (tx + hit_w).min(rect.x + rect.width)
                } else {
                    rect.x + rect.width
                };
                if x < hit_x || x > hit_right || y < ty || y > ty + tl {
                    return None;
                }
                Some(ScrollbarHit {
                    node_id,
                    axis: ScrollAxis::Vertical,
                    on_thumb: y >= ry && y <= ry + rh,
                    thumb_origin: ry,
                    thumb_len: rh,
                    track_origin: ty,
                    track_len: tl,
                    viewport_len: rect.height,
                    content_len: spec.content_extent,
                })
            }
            ScrollAxis::Horizontal => {
                let (tx, ty, tl, th) = style.horizontal_track_for(vp, hovered, active);
                let (rx, _, rw, _) = style.horizontal_thumb_rect_for(
                    vp,
                    &state,
                    spec.content_extent,
                    hovered,
                    active,
                )?;
                let hit_h = th.max(style.hover_width).max(MIN_HIT_THICKNESS);
                let hit_y = (ty + th - hit_h).max(rect.y);
                if x < tx || x > tx + tl || y < hit_y || y > rect.y + rect.height {
                    return None;
                }
                Some(ScrollbarHit {
                    node_id,
                    axis: ScrollAxis::Horizontal,
                    on_thumb: x >= rx && x <= rx + rw,
                    thumb_origin: rx,
                    thumb_len: rw,
                    track_origin: tx,
                    track_len: tl,
                    viewport_len: rect.width,
                    content_len: spec.content_extent,
                })
            }
        }
    }
}
