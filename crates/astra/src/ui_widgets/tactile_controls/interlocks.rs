//! Safety interlocks & physical confirmations:
//! - Slide-to-confirm rail (`slide_to_confirm_view`)
//! - Hold-to-confirm radial charge ring (`hold_to_confirm_view`)
//! - Aviation guarded flip-cover safety switch (`guarded_switch_view`)

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Visual configuration for a slide-to-confirm safety rail.
#[derive(Debug, Clone)]
pub struct SlideConfirmSpec {
    pub prompt: String,
    pub confirmed_label: String,
    /// Normalized slide position `0.0..=1.0`.
    pub progress: f32,
    pub confirmed: bool,
    pub accent: Color,
}

impl Default for SlideConfirmSpec {
    fn default() -> Self {
        Self {
            prompt: "SLIDE TO DEPLOY".into(),
            confirmed_label: "DEPLOYED".into(),
            progress: 0.0,
            confirmed: false,
            accent: Color::rgba(0.24, 0.84, 0.52, 1.0),
        }
    }
}

/// Paints a recessed slide-to-confirm safety rail with chevron guides and physical thumb handle.
pub fn paint_slide_to_confirm(ctx: &mut DrawCtx<'_>, spec: &SlideConfirmSpec) {
    let rect = ctx.rect;
    let r = (rect.height * 0.5).min(24.0);
    let track_col = if spec.confirmed {
        Color::rgba(spec.accent.r * 0.25, spec.accent.g * 0.25, spec.accent.b * 0.25, 1.0)
    } else {
        Color::rgba(0.08, 0.09, 0.11, 1.0)
    };
    ctx.clear(track_col, r);

    let p = if spec.confirmed { 1.0 } else { spec.progress.clamp(0.0, 1.0) };
    let pad = 4.0;
    let thumb_w = (rect.height - pad * 2.0).max(28.0);
    let travel = (rect.width - pad * 2.0 - thumb_w).max(1.0);
    let fill_w = (pad + thumb_w * 0.5 + travel * p).min(rect.width - pad);

    // Progress wake behind the handle.
    ctx.rounded_rect(
        pad,
        pad,
        fill_w.max(thumb_w),
        rect.height - pad * 2.0,
        (r - 2.0).max(4.0),
        Color::rgba(spec.accent.r, spec.accent.g, spec.accent.b, if spec.confirmed { 0.42 } else { 0.22 }),
    );

    let label = if spec.confirmed { &spec.confirmed_label } else { &spec.prompt };
    let lbl_col = if spec.confirmed { spec.accent } else { Color::rgba(0.84, 0.87, 0.92, (1.0 - p * 0.7).max(0.25)) };
    ctx.text(thumb_w * 0.5, 0.0, rect.width - thumb_w * 0.5, rect.height, label, 11.5, lbl_col);

    // Tactile ribbed thumb handle.
    let tx = pad + travel * p;
    let th = rect.height - pad * 2.0;
    let thumb_col = if spec.confirmed { spec.accent } else { Color::rgba(0.88, 0.90, 0.94, 1.0) };
    ctx.rounded_rect(tx, pad, thumb_w, th, (r - 2.0).max(4.0), thumb_col);
    let grip_col = Color::rgba(0.12, 0.14, 0.18, 0.65);
    let cx = tx + thumb_w * 0.5;
    let cy = pad + th * 0.5;
    ctx.line(cx - 4.0, cy - 6.0, cx + 2.0, cy, 2.0, grip_col);
    ctx.line(cx + 2.0, cy, cx - 4.0, cy + 6.0, 2.0, grip_col);
}

/// Interactive slide-to-confirm rail: drag handle past 88% to lock confirmed, else springs back to 0.
pub fn slide_to_confirm_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: SlideConfirmSpec,
    mut on_progress: impl FnMut(f32, bool) + 'static,
) -> impl View {
    let mut cur = if spec.confirmed { 1.0 } else { spec.progress.clamp(0.0, 1.0) };
    let confirmed = spec.confirmed;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_slide_to_confirm(&mut ctx, &paint_spec);
        },
        move |ev| {
            if confirmed {
                return;
            }
            match ev {
                CanvasPointerEvent::Down { x, rect, .. }
                | CanvasPointerEvent::Drag { x, rect, .. } => {
                    let thumb = (rect.height - 8.0).max(28.0);
                    let travel = (rect.width - 8.0 - thumb).max(1.0);
                    cur = ((x - 4.0 - thumb * 0.5) / travel).clamp(0.0, 1.0);
                    let done = cur >= 0.88;
                    on_progress(if done { 1.0 } else { cur }, done);
                }
                CanvasPointerEvent::Up { .. } if cur < 0.88 => {
                    cur = 0.0;
                    on_progress(0.0, false);
                }
                _ => {}
            }
        },
    )
}

/// Visual configuration for a hold-to-confirm radial charge ring button.
#[derive(Debug, Clone)]
pub struct HoldConfirmSpec {
    pub label: String,
    /// Charge fraction `0.0..=1.0` (`1.0` triggers confirmed state).
    pub charge: f32,
    pub accent: Color,
}

impl Default for HoldConfirmSpec {
    fn default() -> Self {
        Self {
            label: "PURGE".into(),
            charge: 0.0,
            accent: Color::rgba(0.96, 0.30, 0.28, 1.0),
        }
    }
}

/// Paints a circular hold-to-confirm button with a segmented radial charge ring.
pub fn paint_hold_to_confirm(ctx: &mut DrawCtx<'_>, spec: &HoldConfirmSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.08, 0.09, 0.11, 1.0), 10.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.48;
    let r = (rect.width.min(rect.height) * 0.34).max(22.0);
    let charge = spec.charge.clamp(0.0, 1.0);
    let armed = charge >= 0.99;

    // Inner recessed button cap.
    let cap_col = if armed {
        Color::rgba(spec.accent.r * 0.35, spec.accent.g * 0.35, spec.accent.b * 0.35, 1.0)
    } else {
        Color::rgba(0.16, 0.17, 0.20, 1.0)
    };
    ctx.circle(cx, cy, r - 4.0, cap_col);

    // Background ring + active radial charge arc using polylines.
    let steps = 36;
    let mut bg_pts = Vec::with_capacity(steps + 1);
    let mut fg_pts = Vec::with_capacity(steps + 1);
    let active_steps = ((steps as f32) * charge).round() as usize;
    for i in 0..=steps {
        let ang = -PI * 0.5 + (i as f32 / steps as f32) * PI * 2.0;
        let pt = (cx + ang.cos() * r, cy + ang.sin() * r);
        bg_pts.push(pt);
        if i <= active_steps && charge > 0.01 {
            fg_pts.push(pt);
        }
    }
    ctx.polyline(&bg_pts, 4.0, Color::rgba(1.0, 1.0, 1.0, 0.10));
    if fg_pts.len() >= 2 {
        ctx.polyline(&fg_pts, 4.5, spec.accent);
    }

    let center_lbl = if armed { "DONE" } else { &spec.label };
    ctx.text(cx - r, cy - 10.0, r * 2.0, 20.0, center_lbl, 11.0, if armed { spec.accent } else { Color::rgba(0.95, 0.95, 0.97, 1.0) });
    let pct = format!("{:.0}%", charge * 100.0);
    ctx.text(0.0, rect.height - 16.0, rect.width, 14.0, &pct, 9.5, Color::rgba(0.70, 0.74, 0.80, 0.9));
}

/// Interactive hold-to-confirm charge button: press & drag or repeated clicks charge the ring to 100%.
pub fn hold_to_confirm_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: HoldConfirmSpec,
    mut on_charge: impl FnMut(f32) + 'static,
) -> impl View {
    let mut cur = spec.charge.clamp(0.0, 1.0);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_hold_to_confirm(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { .. } => {
                cur = if cur >= 0.99 { 0.0 } else { (cur + 0.34).min(1.0) };
                on_charge(cur);
            }
            CanvasPointerEvent::Drag { .. } => {
                cur = (cur + 0.04).min(1.0);
                on_charge(cur);
            }
            _ => {}
        },
    )
}

/// Visual configuration for an aviation/industrial guarded safety flip-cover switch.
#[derive(Debug, Clone)]
pub struct GuardedSwitchSpec {
    pub label: String,
    /// Stage 1: translucent red flip-cover lifted (`true` = armed/open, `false` = shielded).
    pub cover_open: bool,
    /// Stage 2: switch engaged (only possible when `cover_open == true`).
    pub engaged: bool,
}

impl Default for GuardedSwitchSpec {
    fn default() -> Self {
        Self {
            label: "IGNITION".into(),
            cover_open: false,
            engaged: false,
        }
    }
}

/// Paints a two-stage guarded safety switch with hinged translucent red flip-cover and LED indicator.
pub fn paint_guarded_switch(ctx: &mut DrawCtx<'_>, spec: &GuardedSwitchSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.09, 0.10, 0.12, 1.0), 8.0);

    let cx = rect.width * 0.5;
    let body_w = (rect.width - 24.0).max(40.0);
    let body_x = cx - body_w * 0.5;
    let body_y = 24.0;
    let body_h = (rect.height - 46.0).max(52.0);

    ctx.text(0.0, 4.0, rect.width, 14.0, &spec.label, 10.0, Color::rgba(0.86, 0.88, 0.92, 0.92));

    // Metallic mounting plate + hazard stripe bezel.
    ctx.rounded_rect(body_x, body_y, body_w, body_h, 6.0, Color::rgba(0.16, 0.18, 0.21, 1.0));
    ctx.circle(cx, body_y + body_h * 0.54, 15.0, Color::rgba(0.07, 0.08, 0.10, 1.0));

    // Illuminated toggle stalk underneath the guard.
    let led_col = if spec.engaged {
        Color::rgba(0.24, 0.94, 0.50, 1.0)
    } else if spec.cover_open {
        Color::rgba(0.98, 0.72, 0.18, 1.0)
    } else {
        Color::rgba(0.32, 0.34, 0.38, 1.0)
    };
    ctx.circle(cx, body_y + 10.0, 4.0, led_col);

    let stalk_tip = if spec.engaged { body_y + body_h * 0.30 } else { body_y + body_h * 0.76 };
    ctx.line(cx, body_y + body_h * 0.54, cx, stalk_tip, 7.0, Color::rgba(0.76, 0.80, 0.86, 1.0));
    ctx.circle(cx, stalk_tip, 5.5, Color::rgba(0.92, 0.94, 0.98, 1.0));

    // Hinged translucent red safety flip-cover.
    if spec.cover_open {
        ctx.rounded_rect(body_x + 2.0, body_y - 6.0, body_w - 4.0, 14.0, 4.0, Color::rgba(0.88, 0.16, 0.16, 0.88));
        ctx.hairline(body_x + 4.0, body_y + 2.0, body_x + body_w - 4.0, body_y + 2.0, Color::rgba(1.0, 0.75, 0.75, 0.45));
    } else {
        ctx.rounded_rect(body_x + 2.0, body_y + 2.0, body_w - 4.0, body_h - 4.0, 6.0, Color::rgba(0.86, 0.14, 0.14, 0.62));
        ctx.rounded_rect(body_x + 6.0, body_y + 6.0, body_w - 12.0, 8.0, 3.0, Color::rgba(1.0, 0.75, 0.75, 0.25));
    }

    let state_txt = if spec.engaged {
        "ENGAGED"
    } else if spec.cover_open {
        "ARMED"
    } else {
        "SAFE"
    };
    ctx.text(0.0, rect.height - 17.0, rect.width, 14.0, state_txt, 9.5, led_col);
}

/// Interactive two-stage guarded safety switch:
/// Click 1 lifts cover (`SAFE -> ARMED`), Click 2 engages (`ARMED -> ENGAGED`), Click 3 resets (`SAFE`).
pub fn guarded_switch_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: GuardedSwitchSpec,
    mut on_change: impl FnMut(bool, bool) + 'static,
) -> impl View {
    let mut open = spec.cover_open;
    let mut engaged = spec.engaged;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_guarded_switch(&mut ctx, &paint_spec);
        },
        move |ev| {
            if let CanvasPointerEvent::Down { .. } = ev {
                if !open {
                    open = true;
                    engaged = false;
                } else if !engaged {
                    engaged = true;
                } else {
                    open = false;
                    engaged = false;
                }
                on_change(open, engaged);
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::tactile_controls::{
        paint_jog_wheel, paint_rotary_selector, paint_tumbler_lock, JogWheelSpec,
        RotarySelectorSpec, TumblerLockSpec,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn tactile_controls_emit_geometry() {
        let mut dl = DisplayList::default();
        let rect = Rect { x: 0.0, y: 0.0, width: 220.0, height: 110.0 };
        let mut ctx = DrawCtx::new(rect, &mut dl, None);
        paint_jog_wheel(&mut ctx, &JogWheelSpec::default());
        paint_rotary_selector(&mut ctx, &RotarySelectorSpec::default());
        paint_tumbler_lock(&mut ctx, &TumblerLockSpec::default());
        paint_slide_to_confirm(&mut ctx, &SlideConfirmSpec::default());
        paint_hold_to_confirm(&mut ctx, &HoldConfirmSpec { charge: 0.65, ..HoldConfirmSpec::default() });
        paint_guarded_switch(&mut ctx, &GuardedSwitchSpec { cover_open: true, engaged: false, ..GuardedSwitchSpec::default() });
        assert!(dl.commands.len() >= 30);
    }
}
