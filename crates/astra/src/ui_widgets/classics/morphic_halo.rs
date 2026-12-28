//! Squeak / Morphic-inspired **Live Halos** for direct-manipulation inspection.
//!
//! Selecting any live widget sprouts a lightweight perimeter halo of direct handles
//! (Inspect, Move, Resize, Duplicate, Recolor, Delete) plus a live dimension badge,
//! turning any running Astra app or interactive simulation into an in-place studio.

use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};
use std::collections::BTreeMap;

/// Direct-manipulation actions arranged around a selected widget's halo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HaloAction {
    Inspect,
    Move,
    Resize,
    Duplicate,
    Recolor,
    Delete,
}

/// Interactive handle button rendered on the perimeter of a [`MorphicHalo`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HaloHandle {
    pub action: HaloAction,
    pub rect: Rect,
    pub label: &'static str,
    pub color: Color,
}

/// Live direct-manipulation overrides stored per widget node id.
#[derive(Debug, Clone, PartialEq)]
pub struct MorphOverride {
    pub rect: Rect,
    pub accent: Option<Color>,
    pub duplicated: u32,
    pub deleted: bool,
}

/// Computed halo overlay attached to a single live widget target.
#[derive(Debug, Clone, PartialEq)]
pub struct MorphicHalo {
    pub node_id: u64,
    pub target_label: String,
    pub target_rect: Rect,
    pub handles: [HaloHandle; 6],
}

impl MorphicHalo {
    /// Builds a halo around `target_rect` with 6 color-coded Morphic handles.
    #[must_use]
    pub fn attach(node_id: u64, target_label: impl Into<String>, target_rect: Rect) -> Self {
        let s = 22.0_f32;
        let pad = 8.0_f32;
        let x0 = target_rect.x;
        let y0 = target_rect.y;
        let x1 = target_rect.x + target_rect.width;
        let y1 = target_rect.y + target_rect.height;
        let cx = x0 + target_rect.width * 0.5 - s * 0.5;

        let handles = [
            HaloHandle {
                action: HaloAction::Delete,
                rect: Rect::new(x0 - s - pad, y0 - s - pad, s, s),
                label: "X",
                color: Color::rgba(0.92, 0.28, 0.30, 1.0),
            },
            HaloHandle {
                action: HaloAction::Inspect,
                rect: Rect::new(cx, y0 - s - pad, s, s),
                label: "i",
                color: Color::rgba(0.24, 0.58, 0.96, 1.0),
            },
            HaloHandle {
                action: HaloAction::Duplicate,
                rect: Rect::new(x1 + pad, y0 - s - pad, s, s),
                label: "+",
                color: Color::rgba(0.22, 0.76, 0.48, 1.0),
            },
            HaloHandle {
                action: HaloAction::Move,
                rect: Rect::new(x0 - s - pad, y1 + pad, s, s),
                label: "M",
                color: Color::rgba(0.95, 0.68, 0.18, 1.0),
            },
            HaloHandle {
                action: HaloAction::Recolor,
                rect: Rect::new(cx, y1 + pad, s, s),
                label: "C",
                color: Color::rgba(0.76, 0.42, 0.94, 1.0),
            },
            HaloHandle {
                action: HaloAction::Resize,
                rect: Rect::new(x1 + pad, y1 + pad, s, s),
                label: "R",
                color: Color::rgba(0.96, 0.80, 0.22, 1.0),
            },
        ];

        Self {
            node_id,
            target_label: target_label.into(),
            target_rect,
            handles,
        }
    }

    /// Hit-tests `(x, y)` against the 6 perimeter halo handles.
    #[must_use]
    pub fn hit_test(&self, x: f32, y: f32) -> Option<HaloAction> {
        for h in &self.handles {
            if x >= h.rect.x
                && x <= h.rect.x + h.rect.width
                && y >= h.rect.y
                && y <= h.rect.y + h.rect.height
            {
                return Some(h.action);
            }
        }
        None
    }

    /// Applies a pointer drag delta `(dx, dy)` for [`HaloAction::Move`] or [`HaloAction::Resize`].
    #[must_use]
    pub fn apply_drag(&self, action: HaloAction, dx: f32, dy: f32) -> Rect {
        match action {
            HaloAction::Move => Rect::new(
                self.target_rect.x + dx,
                self.target_rect.y + dy,
                self.target_rect.width,
                self.target_rect.height,
            ),
            HaloAction::Resize => Rect::new(
                self.target_rect.x,
                self.target_rect.y,
                (self.target_rect.width + dx).max(24.0),
                (self.target_rect.height + dy).max(20.0),
            ),
            _ => self.target_rect,
        }
    }

    /// Renders the live Morphic bounding frame, dimension readout, and 6 handles onto `ctx`.
    pub fn render(&self, ctx: &mut DrawCtx<'_>, theme: &ThemeTokens) {
        let r = self.target_rect;
        let accent = theme.accent;
        // Bounding frame
        ctx.line(r.x, r.y, r.x + r.width, r.y, 1.5, accent);
        ctx.line(r.x + r.width, r.y, r.x + r.width, r.y + r.height, 1.5, accent);
        ctx.line(r.x + r.width, r.y + r.height, r.x, r.y + r.height, 1.5, accent);
        ctx.line(r.x, r.y + r.height, r.x, r.y, 1.5, accent);

        // Dimension & label badge
        let badge = format!(
            "{}  {}x{}",
            self.target_label,
            r.width.round() as i32,
            r.height.round() as i32
        );
        ctx.rounded_rect(r.x, (r.y - 22.0).max(0.0), 150.0, 18.0, 4.0, theme.surface);
        ctx.text(
            r.x + 6.0,
            (r.y - 20.0).max(0.0),
            142.0,
            16.0,
            badge,
            11.0,
            theme.foreground,
        );

        // 6 perimeter handles
        for h in &self.handles {
            ctx.rounded_rect(
                h.rect.x,
                h.rect.y,
                h.rect.width,
                h.rect.height,
                h.rect.width * 0.5,
                h.color,
            );
            ctx.text(
                h.rect.x + 6.0,
                h.rect.y + 4.0,
                h.rect.width,
                h.rect.height,
                h.label,
                11.0,
                Color::rgba(0.08, 0.08, 0.10, 1.0),
            );
        }
    }
}

/// Manages active Morphic inspection state and live overrides across a running app.
#[derive(Debug, Default, Clone)]
pub struct MorphicOverlayState {
    pub enabled: bool,
    pub selected: Option<MorphicHalo>,
    pub overrides: BTreeMap<u64, MorphOverride>,
}

impl MorphicOverlayState {
    pub fn toggle(&mut self) {
        self.enabled = !self.enabled;
        if !self.enabled {
            self.selected = None;
        }
    }

    pub fn select(&mut self, node_id: u64, label: impl Into<String>, rect: Rect) {
        let effective = self
            .overrides
            .get(&node_id)
            .map_or(rect, |ov| ov.rect);
        self.selected = Some(MorphicHalo::attach(node_id, label, effective));
    }

    pub fn apply_action(&mut self, action: HaloAction, dx: f32, dy: f32) {
        let Some(halo) = self.selected.clone() else {
            return;
        };
        let entry = self
            .overrides
            .entry(halo.node_id)
            .or_insert_with(|| MorphOverride {
                rect: halo.target_rect,
                accent: None,
                duplicated: 0,
                deleted: false,
            });
        match action {
            HaloAction::Move | HaloAction::Resize => {
                let next = halo.apply_drag(action, dx, dy);
                entry.rect = next;
                self.selected = Some(MorphicHalo::attach(halo.node_id, halo.target_label, next));
            }
            HaloAction::Duplicate => entry.duplicated = entry.duplicated.saturating_add(1),
            HaloAction::Delete => {
                entry.deleted = true;
                self.selected = None;
            }
            HaloAction::Recolor => {
                entry.accent = Some(Color::rgba(0.95, 0.45, 0.25, 1.0));
            }
            HaloAction::Inspect => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::DisplayList;

    #[test]
    fn morphic_halo_hit_tests_and_applies_move_and_resize() {
        let halo = MorphicHalo::attach(42, "Slider", Rect::new(100.0, 80.0, 160.0, 32.0));
        let resize_handle = halo.handles[5];
        assert_eq!(
            halo.hit_test(resize_handle.rect.x + 5.0, resize_handle.rect.y + 5.0),
            Some(HaloAction::Resize)
        );
        assert_eq!(halo.hit_test(150.0, 95.0), None);

        let moved = halo.apply_drag(HaloAction::Move, 25.0, -10.0);
        assert_eq!(moved, Rect::new(125.0, 70.0, 160.0, 32.0));

        let shrunk = halo.apply_drag(HaloAction::Resize, -500.0, -500.0);
        assert_eq!(shrunk.width, 24.0);
        assert_eq!(shrunk.height, 20.0);
    }

    #[test]
    fn morphic_halo_renders_frame_and_handles_to_display_list() {
        let halo = MorphicHalo::attach(7, "Plot", Rect::new(40.0, 40.0, 180.0, 100.0));
        let mut dl = DisplayList::new();
        let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 400.0, 300.0), &mut dl, None);
        halo.render(&mut ctx, &ThemeTokens::dark());
        // 4 frame edges + 1 badge rect + 1 badge text + 6*(circle + label) = 18 commands
        assert_eq!(dl.len(), 18);
    }
}
