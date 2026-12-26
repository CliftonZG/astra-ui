//! Dock-divider drag, keyboard resize, and accessibility stepping for [`crate::AstraApp`].
//!
//! A dock boundary is a `"SplitDivider"` child of a `"Dock"` node (not a `"SplitPane"`). It reuses
//! the P0 event wiring (`begin_split_drag` / `drag_split` / `cancel_split_drag` /
//! `handle_split_divider_key`), which delegate here when the divider's owner is a `"Dock"`.
//!
//! The dock model stays authoritative: a divider drag rewrites only the divider's own encoded
//! ratio (so paint + semantics update live and smoothly) and returns the divider's `on_click`
//! resize action to the caller, which calls `DockLayout::resize` and re-renders. On the next frame
//! the re-encoded `DockSpec` reflects the new pane rects.

use crate::dock_geometry::{classify_drop, DropIntent};
use crate::events::EventOutcome;
use crate::AstraApp;
use astra_widgets::SplitAxis;

/// Pointer tab-drag capture state (mirrors the split-divider capture).
#[derive(Debug, Clone)]
pub(crate) struct DragTab {
    /// The `"DockTab"` node being dragged.
    pub tab_node_id: u64,
    /// Pointer position where the press began.
    pub origin: (f32, f32),
    /// Pane the tab started in.
    pub source_pane: u64,
    /// Stable tab key (title-derived).
    pub tab_key: String,
    /// Whether the pointer has moved beyond the activation threshold (a real drag, not a click).
    pub moved: bool,
    /// Latest pointer position seen during the drag (used to resolve the drop on pointer-up).
    pub current: (f32, f32),
}

/// Pointer distance (logical px) a press must travel before it becomes a drag (vs a click).
const TAB_DRAG_THRESHOLD: f32 = 4.0;

/// Axis/thickness/ratio parsed from a dock divider's P0-format label (`"H:thickness:ratio"`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct DockDividerSpec {
    pub axis_horizontal: bool,
    pub thickness: f32,
    pub ratio: f32,
}

impl DockDividerSpec {
    fn decode(label: &str) -> Option<Self> {
        let mut it = label.split(':');
        let axis = it.next()?;
        let thickness = it.next()?.parse().ok()?;
        let ratio = it.next()?.parse().ok()?;
        Some(Self {
            axis_horizontal: axis == "H",
            thickness,
            ratio,
        })
    }

    fn encode(&self) -> String {
        let ax = if self.axis_horizontal { "H" } else { "V" };
        format!("{ax}:{:.1}:{:.4}", self.thickness, self.ratio)
    }
}

impl AstraApp {
    /// Returns the `"Dock"` node id that owns the given `"SplitDivider"` node, if any.
    pub(crate) fn dock_owner_of_divider(&self, divider_id: u64) -> Option<u64> {
        self.nodes.values().find_map(|node| {
            (node.typed_kind() == astra_widgets::WidgetKind::Dock
                && node.children.iter().any(|c| c.id.0 == divider_id))
                .then_some(node.id.0)
        })
    }

    /// Whether `divider_id` is a `"SplitDivider"` owned by a `"Dock"` node.
    pub(crate) fn is_dock_divider(&self, divider_id: u64) -> bool {
        self.is_split_divider_node(divider_id) && self.dock_owner_of_divider(divider_id).is_some()
    }

    fn dock_divider_spec(&self, divider_id: u64) -> Option<DockDividerSpec> {
        self.nodes
            .get(&divider_id)
            .and_then(|n| n.label.as_deref())
            .and_then(DockDividerSpec::decode)
    }

    /// The `on_click` resize action carried by a dock divider.
    fn dock_divider_action(&self, divider_id: u64) -> Option<String> {
        self.nodes.get(&divider_id)?.modifiers.on_click.clone()
    }

    /// Rewrites a dock divider's encoded ratio (clamped to `0.1..=0.9`, matching the model), keeps
    /// its semantics value in sync, and marks it paint-dirty. Returns `true` only when the clamped
    /// ratio actually changed (zero-work on idle).
    pub(crate) fn set_dock_divider_ratio(&mut self, divider_id: u64, new_ratio: f32) -> bool {
        let Some(mut spec) = self.dock_divider_spec(divider_id) else {
            return false;
        };
        let clamped = new_ratio.clamp(0.1, 0.9);
        if (clamped - spec.ratio).abs() < f32::EPSILON {
            return false;
        }
        spec.ratio = clamped;
        let label = spec.encode();
        if let Some(node) = self.nodes.get_mut(&divider_id) {
            node.label = Some(label.into());
        }
        if let Some(mut sem) = self.semantics.get(divider_id).cloned() {
            sem.state.value = Some(format!("{clamped:.4}"));
            self.semantics.upsert(sem);
        }
        self.render.mark_paint_dirty(divider_id);
        true
    }

    /// Pointer-move handler for a dock divider drag. Returns `(needs_redraw, action)`.
    pub(crate) fn drag_dock_divider(&mut self, x: f32, y: f32) -> (bool, Option<String>) {
        let Some(divider_id) = self.interaction.dragging_split_id else {
            return (false, None);
        };
        let (Some((start_x, start_y, start_ratio)), Some(spec)) = (
            self.interaction.split_drag_origin,
            self.dock_divider_spec(divider_id),
        ) else {
            return (false, None);
        };
        // The pixel delta along the moving axis. `H` axis = vertical dividing line = horizontal
        // drag; `V` axis = horizontal dividing line = vertical drag.
        let delta = if spec.axis_horizontal {
            let mut d = x - start_x;
            if self.layout.effective_rtl(divider_id) {
                d = -d;
            }
            d
        } else {
            y - start_y
        };
        // The boundary extent is the combined pane span along the moving axis, recovered from the
        // owning dock's spec (the thin handle rect cannot supply it on the moving axis).
        let extent = self
            .dock_boundary_extent(divider_id, spec.axis_horizontal)
            .unwrap_or(1.0)
            .max(1.0);
        let new_ratio = start_ratio + delta / extent;
        if self.set_dock_divider_ratio(divider_id, new_ratio) {
            (true, self.dock_divider_action(divider_id))
        } else {
            (false, None)
        }
    }

    /// The boundary extent (combined pane span along the moving axis) for a dock divider.
    fn dock_boundary_extent(&self, divider_id: u64, axis_horizontal: bool) -> Option<f32> {
        let owner = self.dock_owner_of_divider(divider_id)?;
        let key = self.nodes.get(&divider_id)?.modifiers.key.as_deref()?;
        let spec = self
            .nodes
            .get(&owner)
            .and_then(|n| n.label.as_deref())
            .and_then(astra_widgets::DockSpec::decode)?;
        let boundary = spec.boundaries().into_iter().find(|b| b.key() == key)?;
        Some(if axis_horizontal {
            boundary.combined.width
        } else {
            boundary.combined.height
        })
    }

    /// Steps a dock divider ratio by `delta`, returning the resize action on a real change.
    fn step_dock_divider(&mut self, divider_id: u64, delta: f32) -> (bool, Option<String>) {
        let Some(spec) = self.dock_divider_spec(divider_id) else {
            return (false, None);
        };
        if self.set_dock_divider_ratio(divider_id, spec.ratio + delta) {
            (true, self.dock_divider_action(divider_id))
        } else {
            (false, None)
        }
    }

    /// Keyboard arrows/Home/End for a focused dock divider. Returns `None` for unrelated keys.
    pub(crate) fn handle_dock_divider_key(
        &mut self,
        divider_id: u64,
        key: &str,
    ) -> Option<EventOutcome> {
        let spec = self.dock_divider_spec(divider_id)?;
        let step = 0.02;
        let is_rtl = self.layout.effective_rtl(divider_id);
        let (changed, action) = match (spec.axis_horizontal, key) {
            (true, "ArrowLeft") => {
                self.step_dock_divider(divider_id, if is_rtl { step } else { -step })
            }
            (true, "ArrowRight") => {
                self.step_dock_divider(divider_id, if is_rtl { -step } else { step })
            }
            (false, "ArrowUp") => self.step_dock_divider(divider_id, -step),
            (false, "ArrowDown") => self.step_dock_divider(divider_id, step),
            (_, "Home") => self.step_dock_divider(divider_id, -1.0),
            (_, "End") => self.step_dock_divider(divider_id, 1.0),
            _ => return None,
        };
        Some(EventOutcome {
            action,
            needs_redraw: changed,
            handled: true,
        })
    }

    /// Accessibility `Increment`/`Decrement` for a dock divider.
    pub(crate) fn dock_divider_accessibility(
        &mut self,
        divider_id: u64,
        increment: bool,
    ) -> Option<EventOutcome> {
        let delta = if increment { 0.02 } else { -0.02 };
        let (changed, action) = self.step_dock_divider(divider_id, delta);
        Some(EventOutcome {
            action,
            needs_redraw: changed,
            handled: true,
        })
    }

    /// Captures a tab drag if the focused node is a `"DockTab"`. Returns `true` on capture.
    pub(crate) fn begin_tab_drag(&mut self, x: f32, y: f32) -> bool {
        let Some(fid) = self
            .hit_targets
            .focused_id()
            .filter(|&id| self.is_dock_tab(id))
        else {
            return false;
        };
        let Some((pane, key)) = self.dock_tab_identity(fid) else {
            return false;
        };
        self.interaction.dragging_tab = Some(DragTab {
            tab_node_id: fid,
            origin: (x, y),
            source_pane: pane,
            tab_key: key,
            moved: false,
            current: (x, y),
        });
        true
    }

    /// Whether `id` is a `"DockTab"` node.
    pub(crate) fn is_dock_tab(&self, id: u64) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|n| n.typed_kind() == astra_widgets::WidgetKind::DockTab)
    }

    /// Parses a `"DockTab"` node's activate action `"{prefix}:activate:{pane}:{key}"` into
    /// `(pane_id, tab_key)`.
    fn dock_tab_identity(&self, id: u64) -> Option<(u64, String)> {
        let action = self.nodes.get(&id)?.modifiers.on_click.as_deref()?;
        let rest = action.split(":activate:").nth(1)?;
        let (pane, key) = rest.split_once(':')?;
        Some((pane.parse().ok()?, key.to_string()))
    }

    /// The command prefix of the dock owning a tab node (parsed from its activate action).
    fn dock_tab_prefix(&self, id: u64) -> Option<String> {
        let action = self.nodes.get(&id)?.modifiers.on_click.as_deref()?;
        action.split(":activate:").next().map(str::to_owned)
    }

    /// Drives a tab drag on pointer-move. Marks the drag "moved" once past the threshold so a
    /// sub-threshold press still resolves as a click/activation. Returns `needs_redraw`.
    pub(crate) fn drag_tab(&mut self, x: f32, y: f32) -> bool {
        let Some(drag) = self.interaction.dragging_tab.as_mut() else {
            return false;
        };
        drag.current = (x, y);
        let dx = x - drag.origin.0;
        let dy = y - drag.origin.1;
        if !drag.moved && (dx * dx + dy * dy).sqrt() >= TAB_DRAG_THRESHOLD {
            drag.moved = true;
        }
        drag.moved
    }

    /// Commits a tab drag on pointer-up, returning the resolved caller action when the drag moved
    /// past the threshold and landed on a drop target. A sub-threshold press returns `None` so the
    /// earlier click/activation stands.
    pub(crate) fn commit_tab_drag(&mut self) -> Option<String> {
        let drag = self.interaction.dragging_tab.take()?;
        if !drag.moved {
            return None;
        }
        let (x, y) = drag.current;
        let owner = self.dock_owner_of_divider_or_tab(drag.tab_node_id)?;
        let spec = self
            .nodes
            .get(&owner)
            .and_then(|n| n.label.as_deref())
            .and_then(astra_widgets::DockSpec::decode)?;
        let origin = self
            .last_rects
            .get(&owner)
            .map(|r| (r.x, r.y))
            .unwrap_or((0.0, 0.0));
        let tab_counts = self.pane_tab_counts(owner);
        let intent = classify_drop(
            &spec,
            origin,
            |pane| tab_counts.get(&pane.0).copied().unwrap_or(0),
            x,
            y,
        )?;
        let prefix = self.dock_tab_prefix(drag.tab_node_id)?;
        Some(encode_drop_action(&prefix, &drag, &intent))
    }

    /// Counts the tab items of each pane in the dock node `owner`.
    fn pane_tab_counts(&self, owner: u64) -> std::collections::BTreeMap<u64, usize> {
        let mut counts = std::collections::BTreeMap::new();
        if let Some(node) = self.nodes.get(&owner) {
            for pane in node
                .children
                .iter()
                .filter(|c| c.typed_kind() == astra_widgets::WidgetKind::DockPane)
            {
                let pid = pane
                    .modifiers
                    .key
                    .as_deref()
                    .and_then(|k| k.strip_prefix("pane:"))
                    .and_then(|s| s.parse::<u64>().ok());
                let bar = pane
                    .children
                    .iter()
                    .find(|c| c.typed_kind() == astra_widgets::WidgetKind::DockTabBar);
                if let (Some(pid), Some(bar)) = (pid, bar) {
                    counts.insert(pid, bar.children.len());
                }
            }
        }
        counts
    }

    /// Finds the `"Dock"` node owning a `"DockTab"` descendant `id`.
    fn dock_owner_of_divider_or_tab(&self, id: u64) -> Option<u64> {
        self.nodes.values().find_map(|node| {
            (node.typed_kind() == astra_widgets::WidgetKind::Dock && node_contains(node, id))
                .then_some(node.id.0)
        })
    }

    /// Cancels an in-progress tab drag. Returns an outcome when a drag was active.
    pub(crate) fn cancel_tab_drag(&mut self) -> Option<EventOutcome> {
        self.interaction.dragging_tab.take().map(|_| EventOutcome {
            action: None,
            needs_redraw: false,
            handled: true,
        })
    }

    /// Keyboard tab moves for a focused `"DockTab"` (all gated behind `Ctrl/Cmd`):
    /// `Ctrl+Alt+Arrow` splits the tab out to a pane edge (keyboard edge-dock, Decision B3);
    /// `Ctrl+Shift+Arrow` moves to the adjacent pane; `Ctrl+Arrow` reorders within the pane.
    ///
    /// Horizontal arrows pick the `Horizontal` split axis, vertical arrows pick `Vertical`.
    /// When both `alt` and `shift` are held, `alt` (split-out) wins (Decision B2). The split-out
    /// branch only emits for a pane with ≥2 tabs — splitting a lone tab is a no-op in the model,
    /// so the key is left unhandled (Decision B1). Emits the same `splittab`/`movetab` action a
    /// drag would, so the caller resolves it identically.
    pub(crate) fn handle_dock_tab_key(
        &mut self,
        tab_id: u64,
        key: &str,
        shift: bool,
        alt: bool,
    ) -> Option<EventOutcome> {
        let (pane, tab_key) = self.dock_tab_identity(tab_id)?;
        let prefix = self.dock_tab_prefix(tab_id)?;
        let owner = self.dock_owner_of_divider_or_tab(tab_id)?;
        let tab_counts = self.pane_tab_counts(owner);
        let count = tab_counts.get(&pane).copied().unwrap_or(1);
        let forward = matches!(key, "ArrowRight" | "ArrowDown");
        let backward = matches!(key, "ArrowLeft" | "ArrowUp");
        if !forward && !backward {
            return None;
        }
        let action = if alt {
            // Split-out (keyboard edge-dock): the source pane is both source and split target,
            // matching `DockLayout::split_with_tab(tab, axis)`. Left/Right → horizontal,
            // Up/Down → vertical. Only panes with ≥2 tabs can split; a lone tab is unhandled.
            if count < 2 {
                return None;
            }
            let ax = if matches!(key, "ArrowLeft" | "ArrowRight") {
                "h"
            } else {
                "v"
            };
            format!("{prefix}:splittab:{pane}:{tab_key}@{pane}:{ax}")
        } else if shift {
            // Move to the adjacent pane (append). The caller resolves the destination pane from
            // its own model; v1 reports a directional move keyed by the current pane.
            let dir = if forward { "next" } else { "prev" };
            format!("{prefix}:movetab:{pane}:{tab_key}->{dir}")
        } else {
            let index = if forward { (count).min(count) } else { 0 };
            format!("{prefix}:movetab:{pane}:{tab_key}->{pane}#{index}")
        };
        Some(EventOutcome {
            action: Some(action),
            needs_redraw: true,
            handled: true,
        })
    }

    /// Cancels an in-progress dock-divider drag, restoring the pre-drag ratio.
    pub(crate) fn cancel_dock_divider_drag(&mut self) -> Option<EventOutcome> {
        let (divider_id, (_, _, origin_ratio)) = (
            self.interaction.dragging_split_id?,
            self.interaction.split_drag_origin?,
        );
        let changed = self.set_dock_divider_ratio(divider_id, origin_ratio);
        self.interaction.dragging_split_id = None;
        self.interaction.split_drag_origin = None;
        Some(EventOutcome {
            action: None,
            needs_redraw: changed,
            handled: true,
        })
    }
}

/// Whether `node` has a descendant with id `id`.
fn node_contains(node: &astra_widgets::ViewNode, id: u64) -> bool {
    node.children
        .iter()
        .any(|c| c.id.0 == id || node_contains(c, id))
}

/// Encodes a resolved drop into a caller action string.
fn encode_drop_action(prefix: &str, drag: &DragTab, intent: &DropIntent) -> String {
    match intent {
        DropIntent::Move { pane, index } => format!(
            "{prefix}:movetab:{}:{}->{}#{index}",
            drag.source_pane, drag.tab_key, pane.0
        ),
        DropIntent::Split { pane, axis } => {
            let ax = match axis {
                SplitAxis::Horizontal => "h",
                SplitAxis::Vertical => "v",
            };
            format!(
                "{prefix}:splittab:{}:{}@{}:{ax}",
                drag.source_pane, drag.tab_key, pane.0
            )
        }
    }
}
