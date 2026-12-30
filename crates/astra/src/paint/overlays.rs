//! Overlay / portal z-layer stack for popovers, dropdowns, menus, tooltips, and modal dialogs.
//!
//! Entries are ordered bottom-to-top in `OverlayStack` so the topmost overlay receives
//! outside-click and Escape dismissal first, and anchored overlays resolve viewport-clamped
//! bounds via [`astra_widgets::OverlayPlacement::resolve`].

pub use crate::paint::overlay_render::OverlayHitTarget;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use astra_style_layout::{ThemeMode, ThemeTokens};
use astra_widgets::{
    ButtonStyle, ContextMenu, Dialog, OverlayPlacement, OverlayRect, SemanticsRoleTag, View,
    ViewExt, ViewNode,
};

const DEFAULT_OVERLAY_GAP: f32 = 6.0;
const DEFAULT_VIEWPORT_MARGIN: f32 = 8.0;

/// Single mounted overlay entry positioned in viewport logical-pixel coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayEntry {
    pub id: String,
    pub rect: Rect,
    pub dismiss_on_outside: bool,
    pub modal_scrim: bool,
    pub content: ViewNode,
}

impl OverlayEntry {
    /// Builds a viewport-clamped context-menu overlay from a [`ContextMenu`] model.
    #[must_use]
    pub fn context_menu(
        id: impl Into<String>,
        anchor_xy: (f32, f32),
        viewport: Rect,
        menu: &ContextMenu,
    ) -> Self {
        let (row_h, sep_h, width) = (28.0_f32, 9.0_f32, 220.0_f32);
        let mut est_h = 12.0_f32;
        let mut list = crate::ui::vstack(2.0);
        for item in &menu.items {
            if item.separator_before {
                est_h += sep_h;
                list = list.push(crate::ui::divider());
            }
            est_h += row_h + 2.0;
            let mut row = crate::ui::hstack(8.0)
                .push(crate::ui::text(&item.label).font_size(12.5))
                .push(crate::ui::spacer());
            if let Some(sc) = &item.shortcut {
                row = row.push(crate::ui::text(sc).font_size(11.0).opacity(0.6));
            }
            let btn = row
                .pad_xy(10.0, 5.0)
                .rounded(5.0)
                .fill_width()
                .height(row_h)
                .role(SemanticsRoleTag::Button)
                .a11y_label(&item.label)
                .on_click_id(&item.id)
                .disabled(!item.enabled)
                .opacity(if item.enabled { 1.0 } else { 0.45 });
            list = list.push(btn);
        }
        let anchor = Rect::new(anchor_xy.0, anchor_xy.1, 1.0, 1.0);
        let rect = OverlayStack::anchored_rect(
            anchor,
            (width, est_h.max(36.0)),
            OverlayPlacement::Bottom,
            viewport,
        );
        let mut next_id = 1;
        Self {
            id: id.into(),
            rect,
            dismiss_on_outside: true,
            modal_scrim: false,
            content: list.pad(6.0).width(width).into_node(&mut next_id),
        }
    }

    /// Builds an anchored, viewport-clamped popover overlay wrapping `content`.
    #[must_use]
    pub fn popover(
        id: impl Into<String>,
        anchor: Rect,
        size: (f32, f32),
        placement: OverlayPlacement,
        viewport: Rect,
        content: impl View,
    ) -> Self {
        let rect = OverlayStack::anchored_rect(anchor, size, placement, viewport);
        let mut next_id = 1;
        Self {
            id: id.into(),
            rect,
            dismiss_on_outside: true,
            modal_scrim: false,
            content: content.into_node(&mut next_id),
        }
    }

    /// Builds a lightweight floating tooltip anchored to `anchor`.
    #[must_use]
    pub fn tooltip(
        id: impl Into<String>,
        anchor: Rect,
        placement: OverlayPlacement,
        viewport: Rect,
        label: impl Into<String>,
    ) -> Self {
        let label = label.into();
        let width = (label.chars().count() as f32 * 7.2 + 20.0).clamp(48.0, 320.0);
        let rect = OverlayStack::anchored_rect(anchor, (width, 28.0), placement, viewport);
        let mut next_id = 1;
        let view = crate::ui::text(label).font_size(12.0).pad_xy(10.0, 5.0);
        Self {
            id: id.into(),
            rect,
            dismiss_on_outside: true,
            modal_scrim: false,
            content: view.into_node(&mut next_id),
        }
    }

    /// Builds a centered modal dialog overlay with backdrop scrim and confirm/cancel actions.
    #[must_use]
    pub fn dialog(
        id: impl Into<String>,
        viewport: Rect,
        size: (f32, f32),
        dialog: &Dialog,
        body: impl View + 'static,
    ) -> Self {
        let w = size.0.min((viewport.width - 32.0).max(160.0));
        let h = size.1.min((viewport.height - 32.0).max(100.0));
        let rect = Rect::new(
            viewport.x + (viewport.width - w) * 0.5,
            viewport.y + (viewport.height - h) * 0.5,
            w,
            h,
        );
        let mut col =
            crate::ui::vstack(10.0).push(crate::ui::text(&dialog.title).font_size(16.0).bold());
        if let Some(text) = &dialog.body {
            col = col.push(crate::ui::text(text).font_size(13.0));
        }
        col = col.push(body);
        if dialog.cancel_label.is_some() || dialog.confirm_label.is_some() {
            let mut actions = crate::ui::hstack(8.0).push(crate::ui::spacer());
            if let Some(cancel) = &dialog.cancel_label {
                actions = actions.push(
                    crate::ui::button(cancel)
                        .style(ButtonStyle::Ghost)
                        .on_click_id("dialog:cancel"),
                );
            }
            if let Some(confirm) = &dialog.confirm_label {
                actions = actions.push(
                    crate::ui::button(confirm)
                        .style(ButtonStyle::Primary)
                        .on_click_id("dialog:confirm"),
                );
            }
            col = col.push(actions);
        }
        let mut next_id = 1;
        Self {
            id: id.into(),
            rect,
            dismiss_on_outside: dialog.dismissible,
            modal_scrim: true,
            content: col.pad(16.0).into_node(&mut next_id),
        }
    }
}

/// Ordered z-layer stack of active overlays (bottom-to-top).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OverlayStack {
    entries: Vec<OverlayEntry>,
}

impl OverlayStack {
    /// Creates an empty overlay stack.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Pushes `entry` onto the top of the overlay stack.
    ///
    /// If an overlay with the same `id` is already present, it is replaced and promoted to top.
    pub fn push(&mut self, entry: OverlayEntry) {
        self.entries.retain(|existing| existing.id != entry.id);
        self.entries.push(entry);
    }

    /// Dismisses the overlay with the given `id`, returning `true` if one was removed.
    pub fn dismiss(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.id != id);
        self.entries.len() != before
    }

    /// Pops the topmost overlay, returning `true` if the stack was non-empty.
    pub fn dismiss_top(&mut self) -> bool {
        self.entries.pop().is_some()
    }

    /// Removes all active overlays.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Returns `true` when no overlays are active.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Background input remains blocked even if a popover is stacked above a modal.
    pub fn has_modal(&self) -> bool {
        self.entries.iter().any(|entry| entry.modal_scrim)
    }

    /// Returns the number of active overlays.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns all active overlays ordered from bottom to top.
    #[must_use]
    pub fn entries(&self) -> &[OverlayEntry] {
        &self.entries
    }

    /// Dismisses the top overlay if it opts into `dismiss_on_outside` and `(x, y)` falls outside
    /// its bounds. Returns `true` if an overlay was dismissed.
    pub fn handle_outside_click(&mut self, x: f32, y: f32) -> bool {
        let should_dismiss = self
            .entries
            .last()
            .is_some_and(|top| top.dismiss_on_outside && !rect_contains(top.rect, x, y));
        if should_dismiss {
            self.entries.pop();
            true
        } else {
            false
        }
    }

    /// Dismisses the top overlay on Escape, returning `true` if an overlay was popped.
    pub fn handle_escape(&mut self) -> bool {
        self.entries.pop().is_some()
    }

    /// Resolves a viewport-clamped rectangle anchored to `anchor` with the preferred `placement`,
    /// flipping to the opposite side when the preferred side overflows `viewport`.
    #[must_use]
    pub fn anchored_rect(
        anchor: Rect,
        size: (f32, f32),
        placement: OverlayPlacement,
        viewport: Rect,
    ) -> Rect {
        let resolved = placement.resolve(
            to_overlay_rect(anchor),
            size,
            to_overlay_rect(viewport),
            DEFAULT_OVERLAY_GAP,
            DEFAULT_VIEWPORT_MARGIN,
        );
        from_overlay_rect(resolved)
    }
}

/// Paints a translucent full-viewport modal scrim behind modal overlays.
#[must_use]
pub fn paint_overlay_scrim(viewport: Rect, theme: &ThemeTokens) -> DisplayList {
    let mut dl = DisplayList::new();
    if viewport.is_empty() {
        return dl;
    }
    let color = match theme.mode {
        ThemeMode::Dark => ColorRgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.56,
        },
        ThemeMode::Light => ColorRgba {
            r: 0.05,
            g: 0.07,
            b: 0.10,
            a: 0.36,
        },
    };
    dl.push(DrawCommand::FillRect {
        rect: viewport,
        color,
    });
    dl
}

fn rect_contains(rect: Rect, x: f32, y: f32) -> bool {
    x >= rect.x && x <= rect.x + rect.width && y >= rect.y && y <= rect.y + rect.height
}

const fn to_overlay_rect(r: Rect) -> OverlayRect {
    OverlayRect::new(r.x, r.y, r.width, r.height)
}

const fn from_overlay_rect(r: OverlayRect) -> Rect {
    Rect::new(r.x, r.y, r.width, r.height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_widgets::{Text, View};

    fn sample_entry(
        id: &str,
        rect: Rect,
        dismiss_on_outside: bool,
        modal_scrim: bool,
    ) -> OverlayEntry {
        let mut next_id = 1;
        OverlayEntry {
            id: id.to_owned(),
            rect,
            dismiss_on_outside,
            modal_scrim,
            content: Text::new(id).into_node(&mut next_id),
        }
    }

    #[test]
    fn stack_push_dismiss_and_escape() {
        let mut stack = OverlayStack::new();
        assert!(stack.is_empty());
        assert!(!stack.handle_escape());

        let r1 = Rect::new(10.0, 10.0, 120.0, 80.0);
        let r2 = Rect::new(40.0, 40.0, 160.0, 100.0);
        stack.push(sample_entry("menu", r1, true, false));
        stack.push(sample_entry("dialog", r2, false, true));
        assert_eq!(stack.len(), 2);
        assert_eq!(stack.entries()[1].id, "dialog");

        // Re-pushing an existing id promotes it to the top without duplicating.
        stack.push(sample_entry("menu", r1, true, false));
        assert_eq!(stack.len(), 2);
        assert_eq!(stack.entries()[1].id, "menu");

        assert!(stack.dismiss("dialog"));
        assert!(!stack.dismiss("missing"));
        assert_eq!(stack.len(), 1);

        assert!(stack.handle_escape());
        assert!(stack.is_empty());
        assert!(!stack.dismiss_top());
    }

    #[test]
    fn outside_click_respects_flag_and_bounds() {
        let mut stack = OverlayStack::new();
        let rect = Rect::new(100.0, 100.0, 200.0, 120.0);
        stack.push(sample_entry("modal", rect, false, true));
        assert!(!stack.handle_outside_click(10.0, 10.0));
        assert_eq!(stack.len(), 1);

        stack.push(sample_entry("popover", rect, true, false));
        assert!(!stack.handle_outside_click(150.0, 150.0));
        assert_eq!(stack.len(), 2);

        assert!(stack.handle_outside_click(10.0, 10.0));
        assert_eq!(stack.len(), 1);
        assert_eq!(stack.entries()[0].id, "modal");

        stack.clear();
        assert!(stack.is_empty());
    }

    #[test]
    fn anchored_rect_flips_and_clamps_to_viewport() {
        let vp = Rect::new(0.0, 0.0, 400.0, 300.0);
        let bottom_anchor = Rect::new(180.0, 260.0, 40.0, 24.0);
        let r =
            OverlayStack::anchored_rect(bottom_anchor, (100.0, 40.0), OverlayPlacement::Bottom, vp);
        assert_eq!(r.y, 260.0 - DEFAULT_OVERLAY_GAP - 40.0);
        assert!(r.x >= DEFAULT_VIEWPORT_MARGIN);
        assert!(r.x + r.width <= vp.width - DEFAULT_VIEWPORT_MARGIN);
    }

    #[test]
    fn paint_overlay_scrim_emits_translucent_fill() {
        let vp = Rect::new(0.0, 0.0, 800.0, 600.0);
        let dark = paint_overlay_scrim(vp, &ThemeTokens::dark());
        assert_eq!(dark.len(), 1);
        match dark.commands[0] {
            DrawCommand::FillRect { rect, color } => {
                assert_eq!(rect, vp);
                assert!(color.a > 0.0 && color.a < 1.0);
            }
            ref other => panic!("expected FillRect, got {other:?}"),
        }

        let light = paint_overlay_scrim(vp, &ThemeTokens::light());
        assert_eq!(light.len(), 1);
        assert!(paint_overlay_scrim(Rect::default(), &ThemeTokens::dark()).is_empty());
    }
}
