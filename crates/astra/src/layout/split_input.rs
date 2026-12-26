//! Divider drag, keyboard resize, and accessibility stepping for [`crate::AstraApp`] split panes.
//!
//! All ratio edits flow through [`AstraApp::set_split_ratio`], which rewrites the `SplitPane`
//! node's encoded ratio, keeps the retained widget tree and divider semantics in sync, and only
//! reports a change when the clamped ratio actually moved (preserving the zero-work invariant).

use crate::events::EventOutcome;
use crate::split::{boundary_px, split_rects};
use crate::AstraApp;
use astra_widgets::{SplitOrientation, SplitSpec};

impl AstraApp {
    /// Returns the `SplitPane` node id that owns the given `"SplitDivider"` node, if any.
    pub(crate) fn split_owner_of_divider(&self, divider_id: u64) -> Option<u64> {
        self.nodes.values().find_map(|node| {
            (node.typed_kind() == astra_widgets::WidgetKind::SplitPane
                && node.children.last().map(|c| c.id.0) == Some(divider_id))
                .then_some(node.id.0)
        })
    }

    /// Returns the decoded [`SplitSpec`] for a `SplitPane` node id.
    pub(crate) fn split_spec(&self, split_id: u64) -> Option<SplitSpec> {
        self.nodes
            .get(&split_id)
            .and_then(|n| n.label.as_deref())
            .and_then(SplitSpec::decode)
    }

    /// Returns `(split_id, spec)` for a divider node id.
    pub(crate) fn split_for_divider(&self, divider_id: u64) -> Option<(u64, SplitSpec)> {
        let split_id = self.split_owner_of_divider(divider_id)?;
        Some((split_id, self.split_spec(split_id)?))
    }

    /// Rewrites the `SplitPane` node's encoded ratio and refreshes its retained geometry.
    ///
    /// Returns `true` only when the clamped ratio actually changed. On a real change the node's
    /// `label`, the divider's semantics value, and the affected rects are updated, and the pane
    /// plus divider are marked paint-dirty, preserving the zero-work invariant on idle frames.
    pub(crate) fn set_split_ratio(&mut self, split_id: u64, new_ratio: f32) -> bool {
        let Some(mut spec) = self.split_spec(split_id) else {
            return false;
        };
        let clamped = self.clamp_ratio_with_extents(split_id, &spec, new_ratio);
        if (clamped - spec.ratio).abs() < f32::EPSILON {
            return false;
        }
        spec.ratio = clamped;
        let encoded = spec.encode();
        let divider_id = self
            .nodes
            .get(&split_id)
            .and_then(|n| n.children.last().map(|c| c.id.0));
        if let Some(node) = self.nodes.get_mut(&split_id) {
            node.label = Some(encoded.into());
        }
        // Keep the divider's encoded ratio and semantics value in sync.
        if let Some(did) = divider_id {
            let new_div_label = self.nodes.get(&did).and_then(|d| {
                d.label.as_deref().map(|l| {
                    let mut it = l.split(':');
                    let axis = it.next().unwrap_or("H");
                    let thick = it.next().unwrap_or("1.0");
                    format!("{axis}:{thick}:{clamped:.4}")
                })
            });
            if let Some(label) = new_div_label {
                if let Some(div) = self.nodes.get_mut(&did) {
                    div.label = Some(label.into());
                }
                if let Some(mut sem) = self.semantics.get(did).cloned() {
                    sem.state.value = Some(format!("{clamped:.4}"));
                    self.semantics.upsert(sem);
                }
                self.render.mark_paint_dirty(did);
            }
        }
        self.render.mark_paint_dirty(split_id);
        // Keep the retained widget tree in sync so the geometry pass reads the new label.
        self.resync_widget_tree();
        self.refresh_split_geometry(split_id);
        true
    }

    /// Rebuilds the widget tree root from the authoritative flat `nodes` map so direct label
    /// edits (e.g. a divider drag) are visible to the geometry pass, which walks the tree.
    fn resync_widget_tree(&mut self) {
        let Some(root_id) = self.widgets.root().map(|r| r.id.0) else {
            return;
        };
        if let Some(root) = self.rebuild_node_tree(root_id) {
            self.widgets.mount_validated(root);
        }
    }

    fn rebuild_node_tree(&self, id: u64) -> Option<astra_widgets::ViewNode> {
        let node = self.nodes.get(&id)?;
        let children = node
            .children
            .iter()
            .filter_map(|c| self.rebuild_node_tree(c.id.0))
            .collect();
        Some(astra_widgets::ViewNode {
            id: node.id,
            kind: node.kind.clone(),
            label: node.label.clone(),
            spacing: node.spacing,
            modifiers: node.modifiers.clone(),
            children,
        })
    }

    /// Clamps a ratio into the band allowed by both `[min_ratio, max_ratio]` and the per-pane
    /// minimum extents, so the stored ratio matches the pinned boundary when dragging into a
    /// clamp bound. Falls back to the plain ratio clamp when the split's extent is unknown.
    fn clamp_ratio_with_extents(&self, split_id: u64, spec: &SplitSpec, ratio: f32) -> f32 {
        let base = spec.clamp_ratio(ratio);
        let Some(parent) = self.last_rects.get(&split_id).copied() else {
            return base;
        };
        let extent = match spec.orientation {
            SplitOrientation::Horizontal => parent.width,
            SplitOrientation::Vertical => parent.height,
        };
        if extent <= f32::EPSILON {
            return base;
        }
        // Re-derive the clamped ratio from the geometry's clamped boundary for the request.
        let mut probe = *spec;
        probe.ratio = base;
        boundary_px(&probe, extent) / extent
    }

    /// Recomputes and writes the three child rects for a single `SplitPane` node from its
    /// current spec, and rebuilds the hit targets so the moved handle is clickable.
    fn refresh_split_geometry(&mut self, split_id: u64) {
        let (Some(spec), Some(node)) = (self.split_spec(split_id), self.nodes.get(&split_id))
        else {
            return;
        };
        let Some(parent) = self.last_rects.get(&split_id).copied() else {
            return;
        };
        let is_rtl = self.layout.effective_rtl(split_id);
        let rects = split_rects(parent, &spec, is_rtl);
        let assigned = [rects.leading, rects.trailing, rects.handle];
        let child_ids: Vec<u64> = node.children.iter().map(|c| c.id.0).collect();
        for (child_id, rect) in child_ids.into_iter().zip(assigned) {
            let prev = self.last_rects.get(&child_id).copied();
            let shift = prev
                .map(|p| (rect.x - p.x, rect.y - p.y))
                .unwrap_or((0.0, 0.0));
            self.shift_child_rects(child_id, shift, rect);
        }
        if let Some(root) = self.widgets.root() {
            self.hit_targets.rebuild_from_rects(root, &self.last_rects);
        }
    }

    /// Sets `child_id`'s rect to `rect` and translates its descendants' retained rects by `shift`.
    fn shift_child_rects(&mut self, child_id: u64, shift: (f32, f32), rect: astra_render::Rect) {
        let descendants = self.collect_descendant_ids(child_id);
        for id in descendants {
            if let Some(r) = self.last_rects.get_mut(&id) {
                r.x += shift.0;
                r.y += shift.1;
                self.render.update_bounds(id, *r);
            }
        }
        self.last_rects.insert(child_id, rect);
        self.render.update_bounds(child_id, rect);
    }

    fn collect_descendant_ids(&self, root: u64) -> Vec<u64> {
        let mut out = Vec::new();
        if let Some(node) = self.nodes.get(&root) {
            for child in &node.children {
                out.push(child.id.0);
                out.extend(self.collect_descendant_ids(child.id.0));
            }
        }
        out
    }

    /// Handles a pointer-move during an active divider drag. Returns `(needs_redraw, action)`.
    pub(crate) fn drag_split(&mut self, x: f32, y: f32) -> (bool, Option<String>) {
        let Some(split_id) = self.interaction.dragging_split_id else {
            return (false, None);
        };
        if self.is_dock_divider(split_id) {
            return self.drag_dock_divider(x, y);
        }
        let Some((start_x, start_y, start_ratio)) = self.interaction.split_drag_origin else {
            return (false, None);
        };
        let Some(spec) = self.split_spec(split_id) else {
            return (false, None);
        };
        let Some(parent) = self.last_rects.get(&split_id).copied() else {
            return (false, None);
        };
        let (extent, delta) = match spec.orientation {
            SplitOrientation::Horizontal => {
                let mut d = x - start_x;
                if self.layout.effective_rtl(split_id) {
                    d = -d;
                }
                (parent.width.max(1.0), d)
            }
            SplitOrientation::Vertical => (parent.height.max(1.0), y - start_y),
        };
        let new_ratio = start_ratio + delta / extent;
        if self.set_split_ratio(split_id, new_ratio) {
            let action = self.split_resize_action(split_id);
            (true, action)
        } else {
            (false, None)
        }
    }

    /// Steps a split's ratio by `delta` (positive grows the leading pane). Returns the resize
    /// action id when the clamped ratio changed.
    pub(crate) fn step_split_ratio(&mut self, split_id: u64, delta: f32) -> (bool, Option<String>) {
        let Some(spec) = self.split_spec(split_id) else {
            return (false, None);
        };
        if self.set_split_ratio(split_id, spec.ratio + delta) {
            (true, self.split_resize_action(split_id))
        } else {
            (false, None)
        }
    }

    /// Jumps a split to its min (`to_min = true`) or max ratio.
    pub(crate) fn jump_split_ratio(
        &mut self,
        split_id: u64,
        to_min: bool,
    ) -> (bool, Option<String>) {
        let Some(spec) = self.split_spec(split_id) else {
            return (false, None);
        };
        let target = if to_min {
            spec.min_ratio
        } else {
            spec.max_ratio
        };
        if self.set_split_ratio(split_id, target) {
            (true, self.split_resize_action(split_id))
        } else {
            (false, None)
        }
    }

    /// The `on_resize_id` action for a split's divider (its `on_click` modifier), if set.
    fn split_resize_action(&self, split_id: u64) -> Option<String> {
        self.nodes
            .get(&split_id)?
            .children
            .last()
            .and_then(|d| d.modifiers.on_click.clone())
    }

    /// Returns `true` if `id` is a `"SplitDivider"` node.
    pub(crate) fn is_split_divider_node(&self, id: u64) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|n| n.typed_kind() == astra_widgets::WidgetKind::SplitDivider)
    }

    /// Captures a divider drag if the currently focused node is a `"SplitDivider"`. Records the
    /// owning split and its pre-drag ratio. Returns `true` when a drag was captured.
    pub(crate) fn begin_split_drag(&mut self, x: f32, y: f32) -> bool {
        let Some(fid) = self
            .hit_targets
            .focused_id()
            .filter(|&id| self.is_split_divider_node(id))
        else {
            return false;
        };
        // A dock divider is captured by its own id (its owner is a `"Dock"`, not a `"SplitPane"`).
        if self.is_dock_divider(fid) {
            if let Some(ratio) = self.dock_divider_ratio(fid) {
                self.interaction.dragging_split_id = Some(fid);
                self.interaction.split_drag_origin = Some((x, y, ratio));
                return true;
            }
            return false;
        }
        let Some((split_id, spec)) = self.split_for_divider(fid) else {
            return false;
        };
        self.interaction.dragging_split_id = Some(split_id);
        self.interaction.split_drag_origin = Some((x, y, spec.ratio));
        true
    }

    /// Current ratio encoded on a dock divider's P0-format label.
    fn dock_divider_ratio(&self, divider_id: u64) -> Option<f32> {
        self.nodes
            .get(&divider_id)
            .and_then(|n| n.label.as_deref())
            .and_then(|l| l.split(':').nth(2))
            .and_then(|r| r.parse().ok())
    }

    /// Cancels an in-progress divider drag, restoring the pre-drag ratio. Returns an outcome when
    /// a drag was active so the caller can short-circuit `Escape` handling.
    pub(crate) fn cancel_split_drag(&mut self) -> Option<EventOutcome> {
        let split_id = self.interaction.dragging_split_id?;
        if self.is_dock_divider(split_id) {
            return self.cancel_dock_divider_drag();
        }
        let (split_id, (_, _, origin_ratio)) = (
            self.interaction.dragging_split_id?,
            self.interaction.split_drag_origin?,
        );
        let changed = self.set_split_ratio(split_id, origin_ratio);
        self.interaction.dragging_split_id = None;
        self.interaction.split_drag_origin = None;
        Some(EventOutcome {
            action: None,
            needs_redraw: changed,
            handled: true,
        })
    }

    /// Arrow/Home/End resizing for a focused `"SplitDivider"`. Returns `None` for other keys so
    /// the caller can fall through to its default handling.
    pub(crate) fn handle_split_divider_key(
        &mut self,
        divider_id: u64,
        key: &str,
    ) -> Option<EventOutcome> {
        if self.is_dock_divider(divider_id) {
            return self.handle_dock_divider_key(divider_id, key);
        }
        let (split_id, spec) = self.split_for_divider(divider_id)?;
        let step = spec.keyboard_step;
        let is_rtl = self.layout.effective_rtl(split_id);
        let (changed, action) = match (spec.orientation, key) {
            (SplitOrientation::Horizontal, "ArrowLeft") => {
                self.step_split_ratio(split_id, if is_rtl { step } else { -step })
            }
            (SplitOrientation::Horizontal, "ArrowRight") => {
                self.step_split_ratio(split_id, if is_rtl { -step } else { step })
            }
            (SplitOrientation::Vertical, "ArrowUp") => self.step_split_ratio(split_id, -step),
            (SplitOrientation::Vertical, "ArrowDown") => self.step_split_ratio(split_id, step),
            (_, "Home") => self.jump_split_ratio(split_id, true),
            (_, "End") => self.jump_split_ratio(split_id, false),
            _ => return None,
        };
        Some(EventOutcome {
            action,
            needs_redraw: changed,
            handled: true,
        })
    }

    /// Accessibility `Increment`/`Decrement` for a `"SplitDivider"` node.
    pub(crate) fn split_divider_accessibility(
        &mut self,
        divider_id: u64,
        increment: bool,
    ) -> Option<EventOutcome> {
        let (split_id, spec) = self.split_for_divider(divider_id)?;
        let delta = if increment {
            spec.keyboard_step
        } else {
            -spec.keyboard_step
        };
        let (changed, action) = self.step_split_ratio(split_id, delta);
        Some(EventOutcome {
            action,
            needs_redraw: changed,
            handled: true,
        })
    }
}
