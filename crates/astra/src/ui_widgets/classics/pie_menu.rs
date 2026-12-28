//! Don Hopkins & Alias|Wavefront-inspired **Pie Menus & Marking Menus**.
//!
//! Combines radial equidistant menus (novice mode, shown after a brief dwell) with
//! immediate directional flicks and compound multi-stroke gestures (expert "marking"
//! mode, triggered before the menu even renders). Integrates directly with
//! [`Command`](super::responder_chain::Command) and [`DrawCtx`].

use super::responder_chain::Command;
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::{FillRule, VectorPath};
use astra_style_layout::{Color, ThemeTokens};
use std::f32::consts::{FRAC_PI_2, TAU};

/// One radial slice in a pie or marking menu, optionally containing a nested submenu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieItem {
    pub id: String,
    pub label: String,
    pub command: Option<Command>,
    pub submenu: Vec<PieItem>,
}

impl PieItem {
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            command: None,
            submenu: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_command(mut self, cmd: Command) -> Self {
        self.command = Some(cmd);
        self
    }

    #[must_use]
    pub fn with_submenu(mut self, items: Vec<PieItem>) -> Self {
        self.submenu = items;
        self
    }
}

/// Geometry and timing parameters separating novice pie display from expert marking flicks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PieMenuConfig {
    /// Center deadzone radius in pixels; releasing inside cancels safely.
    pub inner_deadzone: f32,
    /// Outer visual radius of the pie ring in pixels.
    pub outer_radius: f32,
    /// Minimum flick distance in pixels to trigger an expert mark.
    pub mark_min_distance: f32,
    /// Dwell time in seconds before the visual pie pops up (Kurtenbach threshold).
    pub popup_delay_secs: f32,
    /// Minimum turning angle in degrees that splits a compound mark into a submenu step.
    pub corner_angle_deg: f32,
    /// Center angle of slice `0` in radians (default `-PI/2` = 12 o'clock / North).
    pub start_angle_rad: f32,
}

impl Default for PieMenuConfig {
    fn default() -> Self {
        Self {
            inner_deadzone: 18.0,
            outer_radius: 96.0,
            mark_min_distance: 28.0,
            popup_delay_secs: 0.22,
            corner_angle_deg: 38.0,
            start_angle_rad: -FRAC_PI_2,
        }
    }
}

/// Result of completing a pie or marking menu gesture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PieOutcome {
    Cancelled,
    Selected {
        item_id: String,
        label: String,
        command: Option<Command>,
        /// `true` if the user flicked before the visual menu popped up.
        was_expert_mark: bool,
    },
}

/// Active pie/marking menu interaction session.
#[derive(Debug, Clone)]
pub struct PieMenuState {
    pub config: PieMenuConfig,
    pub items: Vec<PieItem>,
    pub active: bool,
    pub visual_open: bool,
    pub origin: (f32, f32),
    pub cursor: (f32, f32),
    pub elapsed_secs: f32,
    pub hovered_index: Option<usize>,
    pub trail: Vec<(f32, f32)>,
}

impl PieMenuState {
    #[must_use]
    pub fn new(items: Vec<PieItem>, config: PieMenuConfig) -> Self {
        Self {
            config,
            items,
            active: false,
            visual_open: false,
            origin: (0.0, 0.0),
            cursor: (0.0, 0.0),
            elapsed_secs: 0.0,
            hovered_index: None,
            trail: Vec::new(),
        }
    }

    /// Opens a new pie/marking session centered on `(x, y)`.
    pub fn open(&mut self, x: f32, y: f32) {
        self.active = true;
        self.visual_open = false;
        self.origin = (x, y);
        self.cursor = (x, y);
        self.elapsed_secs = 0.0;
        self.hovered_index = None;
        self.trail.clear();
        self.trail.push((x, y));
    }

    /// Advances the dwell timer; opens the visual pie once `popup_delay_secs` elapses.
    pub fn tick(&mut self, dt_secs: f32) {
        if !self.active || !dt_secs.is_finite() || dt_secs <= 0.0 {
            return;
        }
        self.elapsed_secs += dt_secs;
        if self.elapsed_secs >= self.config.popup_delay_secs {
            self.visual_open = true;
        }
    }

    /// Updates cursor/stylus position during an active drag or flick.
    pub fn pointer_move(&mut self, x: f32, y: f32) {
        if !self.active {
            return;
        }
        self.cursor = (x, y);
        if let Some(&(lx, ly)) = self.trail.last() {
            let d2 = (x - lx).powi(2) + (y - ly).powi(2);
            if d2 >= 9.0 {
                self.trail.push((x, y));
            }
        } else {
            self.trail.push((x, y));
        }

        let dx = x - self.origin.0;
        let dy = y - self.origin.1;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist < self.config.inner_deadzone || self.items.is_empty() {
            self.hovered_index = None;
        } else {
            self.hovered_index = Some(slice_index_for_angle(
                dy.atan2(dx),
                self.items.len(),
                self.config.start_angle_rad,
            ));
        }
    }

    fn selected_outcome(item: &PieItem, was_expert_mark: bool) -> PieOutcome {
        PieOutcome::Selected {
            item_id: item.id.clone(),
            label: item.label.clone(),
            command: item.command.clone(),
            was_expert_mark,
        }
    }

    /// Finishes the gesture at `(x, y)` and returns the selected item or cancellation.
    ///
    /// Automatically handles both single-stroke flicks and compound multi-stroke
    /// zig-zag marks into nested submenus.
    pub fn pointer_up(&mut self, x: f32, y: f32) -> PieOutcome {
        if !self.active {
            return PieOutcome::Cancelled;
        }
        self.pointer_move(x, y);
        let was_expert_mark = !self.visual_open;
        self.active = false;
        self.visual_open = false;

        let dx = x - self.origin.0;
        let dy = y - self.origin.1;
        let release_dist = (dx * dx + dy * dy).sqrt();

        // In novice mode (visual pie open), final cursor position determines selection or cancel.
        if !was_expert_mark {
            if release_dist < self.config.inner_deadzone || self.items.is_empty() {
                return PieOutcome::Cancelled;
            }
            let idx = slice_index_for_angle(
                dy.atan2(dx),
                self.items.len(),
                self.config.start_angle_rad,
            );
            return Self::selected_outcome(&self.items[idx], false);
        }

        // Expert marking mode: extract directional segments from the stroke trail for compound marks.
        let angles = extract_mark_directions(
            &self.trail,
            self.config.mark_min_distance,
            self.config.corner_angle_deg,
        );

        if angles.is_empty() {
            let dx = x - self.origin.0;
            let dy = y - self.origin.1;
            let dist = (dx * dx + dy * dy).sqrt();
            let min_dist = if was_expert_mark {
                self.config.mark_min_distance
            } else {
                self.config.inner_deadzone
            };
            if dist < min_dist || self.items.is_empty() {
                return PieOutcome::Cancelled;
            }
            let idx = slice_index_for_angle(
                dy.atan2(dx),
                self.items.len(),
                self.config.start_angle_rad,
            );
            return Self::selected_outcome(&self.items[idx], was_expert_mark);
        }

        // Walk the menu / submenu hierarchy along each detected stroke direction.
        let mut current_items = self.items.as_slice();
        let mut chosen: Option<&PieItem> = None;

        for angle in angles {
            if current_items.is_empty() {
                break;
            }
            let idx =
                slice_index_for_angle(angle, current_items.len(), self.config.start_angle_rad);
            let item = &current_items[idx];
            chosen = Some(item);
            if item.submenu.is_empty() {
                break;
            }
            current_items = item.submenu.as_slice();
        }

        chosen.map_or(PieOutcome::Cancelled, |item| Self::selected_outcome(item, was_expert_mark))
    }

    /// Renders either the full radial pie (novice mode) or only the ink marking trail
    /// (expert mode) onto `ctx`.
    pub fn render(&self, ctx: &mut DrawCtx<'_>, theme: &ThemeTokens) {
        if !self.active {
            return;
        }

        if self.visual_open && !self.items.is_empty() {
            let n = self.items.len();
            let step = TAU / n as f32;
            let r_in = self.config.inner_deadzone;
            let r_out = self.config.outer_radius;
            let (cx, cy) = self.origin;

            for (i, item) in self.items.iter().enumerate() {
                let center_angle = self.config.start_angle_rad + i as f32 * step;
                let a0 = center_angle - step * 0.5 + 0.03;
                let a1 = center_angle + step * 0.5 - 0.03;
                let hovered = self.hovered_index == Some(i);

                let fill = if hovered {
                    theme.accent
                } else {
                    theme.surface
                };
                let wedge = annular_wedge_path(cx, cy, r_in, r_out, a0, a1, 10);
                ctx.path_fill(&wedge, FillRule::NonZero, fill);

                let label_r = (r_in + r_out) * 0.52;
                let lx = cx + label_r * center_angle.cos() - 28.0;
                let ly = cy + label_r * center_angle.sin() - 8.0;
                let text_col = if hovered {
                    Color::rgba(0.06, 0.07, 0.09, 1.0)
                } else {
                    theme.foreground
                };
                ctx.text(lx, ly, 60.0, 16.0, item.label.clone(), 11.0, text_col);
            }

            // Center cancel ring
            ctx.circle(cx, cy, r_in * 0.72, theme.background);
        }

        // Ink marking trail (always visible during active mark)
        if self.trail.len() >= 2 {
            ctx.polyline(&self.trail, 2.2, theme.accent);
        }
    }
}

/// Maps an angle in radians to the slice index whose bisector is closest,
/// with slice `0` centered on `start_angle_rad`.
#[must_use]
pub fn slice_index_for_angle(angle_rad: f32, slice_count: usize, start_angle_rad: f32) -> usize {
    if slice_count <= 1 {
        return 0;
    }
    let step = TAU / slice_count as f32;
    let shifted = (angle_rad - start_angle_rad + step * 0.5).rem_euclid(TAU);
    ((shifted / step).floor() as usize) % slice_count
}

/// Segments a pointer trail into directional headings at inflection corners
/// `>= corner_angle_deg`, enabling compound hierarchical marking menus.
fn extract_mark_directions(
    trail: &[(f32, f32)],
    min_seg_len: f32,
    corner_angle_deg: f32,
) -> Vec<f32> {
    if trail.len() < 2 {
        return Vec::new();
    }
    let corner_rad = corner_angle_deg.to_radians();
    let mut anchors = vec![trail[0]];

    if trail.len() >= 3 {
        let mut seg_start = trail[0];
        let mut prev_dir: Option<(f32, f32)> = None;

        for i in 1..trail.len() - 1 {
            let p = trail[i];
            let dx = p.0 - seg_start.0;
            let dy = p.1 - seg_start.1;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < min_seg_len {
                continue;
            }
            let dir = (dx / dist, dy / dist);
            let next = trail[i + 1];
            let ndx = next.0 - p.0;
            let ndy = next.1 - p.1;
            let ndist = (ndx * ndx + ndy * ndy).sqrt();
            if ndist > 1e-3 {
                let ndir = (ndx / ndist, ndy / ndist);
                let ref_dir = prev_dir.unwrap_or(dir);
                let dot = (ref_dir.0 * ndir.0 + ref_dir.1 * ndir.1).clamp(-1.0, 1.0);
                let turn = dot.acos();
                if turn >= corner_rad {
                    anchors.push(p);
                    seg_start = p;
                    prev_dir = None;
                    continue;
                }
            }
            prev_dir = Some(dir);
        }
    }

    if let Some(&last) = trail.last() {
        anchors.push(last);
    }

    let mut directions = Vec::new();
    for pair in anchors.windows(2) {
        let dx = pair[1].0 - pair[0].0;
        let dy = pair[1].1 - pair[0].1;
        let len = (dx * dx + dy * dy).sqrt();
        if len >= min_seg_len {
            directions.push(dy.atan2(dx));
        }
    }
    directions
}

fn annular_wedge_path(
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
    steps: usize,
) -> VectorPath {
    let mut p = VectorPath::new();
    let n = steps.max(2);
    for i in 0..=n {
        let a = a0 + (a1 - a0) * (i as f32 / n as f32);
        let x = cx + r_out * a.cos();
        let y = cy + r_out * a.sin();
        if i == 0 {
            p.move_to(x, y);
        } else {
            p.line_to(x, y);
        }
    }
    for i in (0..=n).rev() {
        let a = a0 + (a1 - a0) * (i as f32 / n as f32);
        p.line_to(cx + r_in * a.cos(), cy + r_in * a.sin());
    }
    p.close();
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;
    use astra_render::{DisplayList, Rect};

    fn compass_menu() -> Vec<PieItem> {
        vec![
            PieItem::new("north", "Zoom In").with_command(Command::ZoomIn),
            PieItem::new("east", "Edit").with_submenu(vec![
                PieItem::new("copy", "Copy").with_command(Command::Copy),
                PieItem::new("paste", "Paste").with_command(Command::Paste),
                PieItem::new("delete", "Delete").with_command(Command::Delete),
                PieItem::new("undo", "Undo").with_command(Command::Undo),
            ]),
            PieItem::new("south", "Zoom Out").with_command(Command::ZoomOut),
            PieItem::new("west", "Reset").with_command(Command::Reset),
        ]
    }

    #[test]
    fn slice_index_centers_cardinal_directions_accurately() {
        // 4 slices with start_angle = -PI/2 (North): N=0, E=1, S=2, W=3
        assert_eq!(slice_index_for_angle(-FRAC_PI_2, 4, -FRAC_PI_2), 0);
        assert_eq!(slice_index_for_angle(0.0, 4, -FRAC_PI_2), 1);
        assert_eq!(slice_index_for_angle(FRAC_PI_2, 4, -FRAC_PI_2), 2);
        assert_eq!(slice_index_for_angle(PI, 4, -FRAC_PI_2), 3);
    }

    #[test]
    fn expert_mark_triggers_immediately_without_waiting_for_popup() {
        let mut menu = PieMenuState::new(compass_menu(), PieMenuConfig::default());
        menu.open(100.0, 100.0);
        menu.tick(0.05); // well below 0.22s popup_delay
        assert!(!menu.visual_open);

        // Quick flick North (-Y)
        let outcome = menu.pointer_up(100.0, 40.0);
        assert_eq!(
            outcome,
            PieOutcome::Selected {
                item_id: "north".into(),
                label: "Zoom In".into(),
                command: Some(Command::ZoomIn),
                was_expert_mark: true,
            }
        );
    }

    #[test]
    fn compound_zig_zag_mark_selects_nested_submenu_item() {
        let mut menu = PieMenuState::new(compass_menu(), PieMenuConfig::default());
        menu.open(100.0, 100.0);
        // Flick East (+X) into "Edit" submenu, then sharp corner North (-Y) -> "Copy"
        menu.pointer_move(140.0, 100.0);
        menu.pointer_move(160.0, 100.0);
        menu.pointer_move(160.0, 60.0);
        let outcome = menu.pointer_up(160.0, 40.0);

        assert_eq!(
            outcome,
            PieOutcome::Selected {
                item_id: "copy".into(),
                label: "Copy".into(),
                command: Some(Command::Copy),
                was_expert_mark: true,
            }
        );
    }

    #[test]
    fn novice_mode_renders_wedges_and_deadzone_cancels() {
        let mut menu = PieMenuState::new(compass_menu(), PieMenuConfig::default());
        menu.open(150.0, 150.0);
        menu.tick(0.30); // exceeds popup_delay_secs
        assert!(menu.visual_open);
        menu.pointer_move(150.0, 100.0);
        assert_eq!(menu.hovered_index, Some(0));

        let mut dl = DisplayList::new();
        let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 300.0, 300.0), &mut dl, None);
        menu.render(&mut ctx, &ThemeTokens::dark());
        assert!(dl.len() >= 9); // 4 wedges + 4 labels + center ring + trail

        // Releasing back inside deadzone cancels
        assert_eq!(menu.pointer_up(152.0, 148.0), PieOutcome::Cancelled);
    }
}
