//! Unified paint-order hit-testing, hover tracking, focus state, and click dispatch.

use astra_render::Rect;
use astra_style_layout::LayoutTree;
use astra_widgets::{SemanticsRoleTag, ViewNode};

/// Interactive hit-test entry generated from the laid-out widget tree.
#[derive(Debug, Clone, PartialEq)]
pub struct HitTarget {
    pub id: u64,
    pub rect: Rect,
    pub action: Option<String>,
    pub on_hover: Option<String>,
    pub on_right_click: Option<String>,
    pub on_middle_click: Option<String>,
    pub on_double_click: Option<String>,
    pub cursor: Option<String>,
    pub focusable: bool,
    pub scrollable: bool,
    /// Explicit accessible role declared via `.role(..)`, used to classify interactivity.
    pub role: Option<SemanticsRoleTag>,
    /// Whether this target accepts activation/focus. Disabled controls stay in the list
    /// (so they still swallow clicks) but are inert and skipped by `Tab` traversal.
    pub enabled: bool,
    /// When `true`, pointer activation leaves the currently focused control untouched.
    pub preserve_focus: bool,
}

impl HitTarget {
    #[must_use]
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.rect.x
            && x <= self.rect.x + self.rect.width
            && y >= self.rect.y
            && y <= self.rect.y + self.rect.height
    }

    /// Whether this target participates in primary-click dispatch.
    ///
    /// A target is *click-transparent* when it has none of the click-participating traits below
    /// (no `on_click`/hover/right/middle/double handler, no cursor, not focusable, not a disabled
    /// control that must still swallow, no interactive role). Such a target still hovers and still
    /// scrolls, but a primary click passes through it to the interactive ancestor beneath.
    ///
    /// Scope note: this is intentionally broader than the motivating "hover-styled child" case.
    /// [`collect_targets`] also admits a node to the hit list for reasons that are *not* about
    /// accepting a click — a `hover_background`/`hover_style` highlight, a `scrollable` container,
    /// or a decorative `Canvas` (`WidgetKind::Canvas`) with no action/role/cursor/focus. None of
    /// those terms appear here, so every such purely decorative/scroll/paint-only node is
    /// click-transparent and a click resolves to the nearest participating ancestor. Without this,
    /// an `on_click` parent wrapping any of them (the idiomatic rail/tab/row pattern, or an
    /// interactive card over a decorative `Canvas`) would have its clicks swallowed by the child.
    fn participates_in_click(&self) -> bool {
        self.action.is_some()
            || self.on_hover.is_some()
            || self.on_right_click.is_some()
            || self.on_middle_click.is_some()
            || self.on_double_click.is_some()
            || self.cursor.is_some()
            || self.focusable
            || !self.enabled
            || self.role.is_some_and(SemanticsRoleTag::is_interactive)
    }
}

/// Result of dispatching a primary click against [`HitTestTree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClickOutcome {
    pub action: Option<String>,
    pub focus_change: Option<(Option<u64>, Option<u64>)>,
    /// `true` when the topmost enabled target had `preserve_focus` set, leaving focus untouched.
    pub preserved_focus: bool,
}

/// Retained hit-test list rebuilt from layout geometry in paint order.
#[derive(Debug, Clone, Default)]
pub struct HitTestTree {
    targets: Vec<HitTarget>,
    scroll_parents: std::collections::BTreeMap<u64, u64>,
    hovered_id: Option<u64>,
    focused_id: Option<u64>,
    /// True when focus was moved via keyboard traversal or programmatic focus (CSS `:focus-visible`).
    /// Pointer clicks clear this so non-text buttons on macOS do not draw a persistent focus ring.
    focus_visible: bool,
}

impl HitTestTree {
    pub(crate) fn forget(&mut self, id: u64) {
        if self.focused_id == Some(id) {
            self.focused_id = None;
            self.focus_visible = false;
        }
        if self.hovered_id == Some(id) {
            self.hovered_id = None;
        }
    }

    /// Updates a live target's hit rect in place (used when a `DropdownSelect` opens/closes).
    pub(crate) fn set_target_rect(&mut self, id: u64, rect: Rect) {
        if let Some(target) = self.targets.iter_mut().find(|t| t.id == id) {
            target.rect = rect;
        }
    }

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Restores a previously hovered node ID across a full remount without losing hover state.
    pub(crate) fn restore_hovered(&mut self, id: Option<u64>) {
        self.hovered_id = id;
    }

    /// Clears targets and interaction state while keeping the target vector allocation warm.
    pub fn clear(&mut self) {
        self.targets.clear();
        self.scroll_parents.clear();
        self.hovered_id = None;
        self.focused_id = None;
        self.focus_visible = false;
    }

    /// Rebuilds hit targets from `root` and computed rects inside `layout`.
    pub fn rebuild_from_layout(&mut self, root: &ViewNode, layout: &LayoutTree) {
        self.targets.clear();
        self.scroll_parents.clear();
        collect_targets(
            root,
            &|id| {
                layout
                    .rect(id)
                    .map(|r| Rect::new(r.x, r.y, r.width, r.height))
            },
            None,
            None,
            self,
        );
    }

    pub(crate) fn rebuild_from_rects(&mut self, root: &ViewNode, rects: &crate::runtime::rect_map::RectMap) {
        self.targets.clear();
        self.scroll_parents.clear();
        collect_targets(root, &|id| rects.get_val(id), None, None, self);
    }

    pub(crate) fn scroll_parent(&self, id: u64) -> Option<u64> {
        self.scroll_parents.get(&id).copied()
    }

    /// All laid-out targets in paint order, including repeated actions.
    /// Iterate in reverse for front-to-back pointer dispatch.
    #[must_use]
    pub fn targets(&self) -> &[HitTarget] {
        &self.targets
    }

    /// Returns the topmost interactive (non-scroll-only) target containing `(x, y)`.
    ///
    /// Drives hover and pointer tracking, so a decorative `hover_styled` node is included
    /// here (it must still highlight under the cursor). Primary-click activation instead uses
    /// `click_target`, which skips such click-transparent nodes.
    #[must_use]
    pub fn hit_test(&self, x: f32, y: f32) -> Option<&HitTarget> {
        self.targets.iter().rev().find(|t| {
            (!t.scrollable
                || t.action.is_some()
                || t.focusable
                || t.on_hover.is_some()
                || t.on_right_click.is_some()
                || t.on_middle_click.is_some()
                || t.on_double_click.is_some()
                || t.cursor.is_some())
                && t.contains(x, y)
        })
    }

    /// Returns the topmost target at `(x, y)` that participates in primary-click dispatch,
    /// passing through purely decorative `hover_styled` nodes (see
    /// `HitTarget::participates_in_click`). This restores pre-hover-highlight click
    /// resolution: a click on a decorative child resolves its interactive ancestor's action.
    #[must_use]
    fn click_target(&self, x: f32, y: f32) -> Option<&HitTarget> {
        self.targets
            .iter()
            .rev()
            .find(|t| t.participates_in_click() && t.contains(x, y))
    }

    /// Returns the topmost scrollable container target containing `(x, y)`.
    #[must_use]
    pub fn scroll_target_at(&self, x: f32, y: f32) -> Option<u64> {
        self.targets
            .iter()
            .rev()
            .find(|t| t.scrollable && t.contains(x, y))
            .map(|t| t.id)
    }

    /// Returns the hit target matching `action` (`on_click_id`).
    #[must_use]
    pub fn target_by_action(&self, action: &str) -> Option<&HitTarget> {
        self.targets
            .iter()
            .find(|t| t.action.as_deref() == Some(action))
    }

    /// Returns the hit target matching `id`.
    #[must_use]
    pub fn target_by_id(&self, id: u64) -> Option<&HitTarget> {
        self.targets.iter().find(|t| t.id == id)
    }

    /// Sets focus explicitly and returns `(prev, next)` when it changed.
    /// Marks focus as keyboard/programmatically visible (`:focus-visible`).
    pub fn set_focus(&mut self, id: Option<u64>) -> Option<(Option<u64>, Option<u64>)> {
        if id == self.focused_id {
            return None;
        }
        let prev = self.focused_id;
        self.focused_id = id;
        self.focus_visible = id.is_some();
        Some((prev, id))
    }

    /// Moves keyboard focus forward to the next focusable target (wrapping around).
    pub fn focus_next(&mut self) -> Option<(Option<u64>, Option<u64>)> {
        self.cycle_focus(true)
    }

    /// Moves keyboard focus backward to the previous focusable target (wrapping around).
    pub fn focus_prev(&mut self) -> Option<(Option<u64>, Option<u64>)> {
        self.cycle_focus(false)
    }

    fn cycle_focus(&mut self, forward: bool) -> Option<(Option<u64>, Option<u64>)> {
        let focusable: Vec<u64> = self
            .targets
            .iter()
            .filter(|t| t.focusable && t.enabled)
            .map(|t| t.id)
            .collect();
        if focusable.is_empty() {
            return None;
        }
        let next = match self
            .focused_id
            .and_then(|cur| focusable.iter().position(|&id| id == cur))
        {
            Some(idx) if forward => focusable[(idx + 1) % focusable.len()],
            Some(idx) => focusable[(idx + focusable.len() - 1) % focusable.len()],
            None if forward => focusable[0],
            None => focusable[focusable.len() - 1],
        };
        self.set_focus(Some(next))
    }

    /// Updates hover state for `(x, y)` and returns `(previous_hovered, next_hovered)` when changed.
    pub fn update_hover(&mut self, x: f32, y: f32) -> Option<(Option<u64>, Option<u64>)> {
        let next = self.hit_test(x, y).map(|t| t.id);
        if next == self.hovered_id {
            return None;
        }
        let prev = self.hovered_id;
        self.hovered_id = next;
        Some((prev, next))
    }

    /// Dispatches a primary click at `(x, y)`, updating focus and returning any `on_click_id`.
    /// Clears `focus_visible` so pointer clicks on non-text controls do not paint a keyboard ring.
    pub fn dispatch_click(&mut self, x: f32, y: f32) -> ClickOutcome {
        let target = self.click_target(x, y).cloned();
        // Controls marked `preserve_focus` (e.g. on-screen keyboard keys) fire their action
        // without stealing focus from an active TextField or clearing focus-visible state.
        if target
            .as_ref()
            .is_some_and(|t| t.enabled && t.preserve_focus)
        {
            return ClickOutcome {
                action: target.and_then(|t| t.action),
                focus_change: None,
                preserved_focus: true,
            };
        }
        // A disabled control still swallows the click (it is the topmost hit), but yields no
        // focus and no action, so controls behind it are not activated.
        let next_focus = target
            .as_ref()
            .filter(|t| t.focusable && t.enabled)
            .map(|t| t.id);
        self.focus_visible = false;
        let focus_change = if next_focus != self.focused_id {
            let prev = self.focused_id;
            self.focused_id = next_focus;
            Some((prev, next_focus))
        } else {
            None
        };
        ClickOutcome {
            action: target.filter(|t| t.enabled).and_then(|t| t.action),
            focus_change,
            preserved_focus: false,
        }
    }

    /// The `on_right_click` action of the topmost enabled target at `(x, y)`, if any. Does not
    /// change focus — a context menu opens without stealing it.
    #[must_use]
    pub fn dispatch_right_click(&self, x: f32, y: f32) -> Option<String> {
        self.targets
            .iter()
            .rev()
            .find(|t| t.enabled && t.on_right_click.is_some() && t.contains(x, y))
            .and_then(|t| t.on_right_click.clone())
    }

    /// Clears hover state when the pointer leaves the window, returning the previous id if any.
    pub fn clear_hover(&mut self) -> Option<u64> {
        self.hovered_id.take()
    }

    #[must_use]
    pub fn hovered_id(&self) -> Option<u64> {
        self.hovered_id
    }

    #[must_use]
    pub fn focused_id(&self) -> Option<u64> {
        self.focused_id
    }

    /// Whether the currently focused node should display a keyboard focus ring (`:focus-visible`).
    #[must_use]
    pub fn focus_visible(&self) -> bool {
        self.focus_visible
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.targets.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.targets.is_empty()
    }
}

fn collect_targets(
    node: &ViewNode,
    rect_for: &impl Fn(u64) -> Option<Rect>,
    clip: Option<Rect>,
    scroll_parent: Option<u64>,
    tree: &mut HitTestTree,
) {
    let kind = node.typed_kind();
    let scrollable = crate::scroll::is_scroll_kind(&node.kind);
    let role = node.modifiers.role;
    let enabled = node.modifiers.enabled != Some(false);
    let preserve_focus = node.modifiers.preserve_focus.unwrap_or(false);
    let role_interactive = role.is_some_and(SemanticsRoleTag::is_interactive);
    let kind_focusable = kind.is_focusable_control();
    // A container becomes a focusable control when it declares an interactive role (D5),
    // unless `preserve_focus` opts it out of taking focus.
    let focusable = (kind_focusable || role_interactive) && !preserve_focus;
    let hover_styled = node.modifiers.hover_enabled != Some(false)
        && (node.modifiers.hover_background.is_some() || node.modifiers.hover_style.is_some());
    let interactive = node.modifiers.on_click.is_some()
        || node.modifiers.on_hover.is_some()
        || node.modifiers.on_right_click.is_some()
        || node.modifiers.on_middle_click.is_some()
        || node.modifiers.on_double_click.is_some()
        || node.modifiers.cursor.is_some()
        || hover_styled
        || kind_focusable
        || role_interactive
        || kind == astra_widgets::WidgetKind::Canvas;
    if interactive || scrollable {
        if let Some(rect) = rect_for(node.id.0).and_then(|rect| {
            let expanded = if let Some(astra_widgets::ControlState::Dropdown(d)) =
                node.typed_state()
            {
                if d.open && !d.options.is_empty() {
                    let row_h = (rect.height - 4.0).clamp(24.0, 30.0);
                    let menu_h = d.options.len().min(8) as f32 * row_h + 12.0;
                    Rect::new(rect.x, rect.y, rect.width, rect.height + menu_h)
                } else {
                    rect
                }
            } else {
                rect
            };
            match clip {
                Some(clip) => expanded.intersect(clip),
                None => Some(expanded),
            }
        }) {
            if rect.width > 0.0 && rect.height > 0.0 {
                if let (true, Some(parent)) = (scrollable, scroll_parent) {
                    tree.scroll_parents.insert(node.id.0, parent);
                }
                tree.targets.push(HitTarget {
                    id: node.id.0,
                    rect,
                    action: node.modifiers.on_click.clone(),
                    on_hover: node.modifiers.on_hover.clone(),
                    on_right_click: node.modifiers.on_right_click.clone(),
                    on_middle_click: node.modifiers.on_middle_click.clone(),
                    on_double_click: node.modifiers.on_double_click.clone(),
                    cursor: node.modifiers.cursor.clone(),
                    focusable,
                    scrollable,
                    role,
                    enabled,
                    preserve_focus,
                });
            }
        }
    }
    let child_clip = if node.modifiers.clip || scrollable {
        rect_for(node.id.0)
            .map(|rect| clip.map_or(rect, |clip| rect.intersect(clip).unwrap_or_default()))
    } else {
        clip
    };
    let parent = if scrollable {
        Some(node.id.0)
    } else {
        scroll_parent
    };
    for child in &node.children {
        collect_targets(child, rect_for, child_clip, parent, tree);
    }
}
