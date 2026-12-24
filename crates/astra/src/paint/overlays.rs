//! Overlay / portal z-layer stack for popovers, dropdowns, menus, tooltips, and modal dialogs.
//!
//! Entries are ordered bottom-to-top in `OverlayStack` so the topmost overlay receives
//! outside-click and Escape dismissal first, and anchored overlays resolve viewport-clamped
//! bounds via [`astra_widgets::OverlayPlacement::resolve`].

use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use astra_style_layout::{ThemeMode, ThemeTokens};
use astra_widgets::{OverlayPlacement, OverlayRect, ViewNode};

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
