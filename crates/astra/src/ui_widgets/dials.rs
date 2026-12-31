//! Analog dual-scale dial indicator (pressure/instrument gauge) and music-software rotary dials
//! (arc-ring VST mini dials & hardware macro knobs with vertical drag and wheel interaction).

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

/// Default 270-degree instrument sweep: bottom-left (135°) clockwise to bottom-right (405°).
pub const SWEEP_START_RAD: f32 = 0.75 * PI;
pub const SWEEP_SPAN_RAD: f32 = 1.5 * PI;

/// Maps normalized `t` (`0.0..=1.0`) to a screen-space angle (radians, clockwise from +X).
#[must_use]
pub fn dial_angle(t: f32) -> f32 {
    SWEEP_START_RAD + t.clamp(0.0, 1.0) * SWEEP_SPAN_RAD
}

/// Configuration for an optional secondary inner scale on [`AnalogDialSpec`] (e.g. `kPa` inside `psi`).
#[derive(Debug, Clone)]
pub struct InnerDialScale {
    pub min: f32,
    pub max: f32,
    pub unit: String,
    pub major_steps: usize,
    pub color: Color,
}

/// Analog instrument dial indicator (pressure gauge, tachometer, VU/meter) with dual scales
/// and a counterweighted needle.
#[derive(Debug, Clone)]
pub struct AnalogDialSpec {
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub unit: String,
    pub major_steps: usize,
    pub minor_per_major: usize,
    pub inner_scale: Option<InnerDialScale>,
    pub face_color: Color,
    pub bezel_color: Color,
    pub tick_color: Color,
    pub needle_color: Color,
}

impl Default for AnalogDialSpec {
    fn default() -> Self {
        Self {
            value: 0.0,
            min: 0.0,
            max: 300.0,
            unit: "psi".into(),
            major_steps: 10,
            minor_per_major: 5,
            inner_scale: Some(InnerDialScale {
                min: 0.0,
                max: 2000.0,
                unit: "kPa".into(),
                major_steps: 5,
                color: Color::rgba(0.80, 0.20, 0.24, 1.0),
            }),
            face_color: Color::rgba(0.95, 0.96, 0.96, 1.0),
            bezel_color: Color::rgba(0.24, 0.26, 0.30, 1.0),
            tick_color: Color::rgba(0.14, 0.16, 0.19, 1.0),
            needle_color: Color::rgba(0.16, 0.18, 0.20, 1.0),
        }
    }
}

impl AnalogDialSpec {
    #[must_use]
    pub fn normalized(&self) -> f32 {
        let span = (self.max - self.min).max(1e-6);
        ((self.value - self.min) / span).clamp(0.0, 1.0)
    }
}

/// Paints a classic circular analog dial indicator with bezel, major/minor ticks, optional
/// inner secondary scale, tapered needle with counterweight, and metallic center hub.
pub fn paint_analog_dial(ctx: &mut DrawCtx<'_>, spec: &AnalogDialSpec) {
    let rect = ctx.rect;
    let cx = rect.width * 0.5;
    let cy = rect.height * 0.5;
    let radius = (rect.width.min(rect.height) * 0.5 - 4.0).max(24.0);

    // Outer chrome/dark bezel + inner lip + dial face.
    ctx.circle(cx, cy, radius, spec.bezel_color);
    ctx.circle(cx, cy, radius * 0.94, Color::rgba(0.76, 0.78, 0.80, 1.0));
    ctx.circle(cx, cy, radius * 0.90, spec.face_color);

    let major = spec.major_steps.max(2);
    let minor = spec.minor_per_major.max(1);
    let total_ticks = major * minor;
    for i in 0..=total_ticks {
        let t = i as f32 / total_ticks as f32;
        let a = dial_angle(t);
        let is_major = i % minor == 0;
        let r_out = radius * 0.72;
        let r_in = if is_major { radius * 0.62 } else { radius * 0.67 };
        ctx.line(
            cx + a.cos() * r_in,
            cy + a.sin() * r_in,
            cx + a.cos() * r_out,
            cy + a.sin() * r_out,
            if is_major { 2.0 } else { 1.0 },
            spec.tick_color,
        );
        if is_major {
            let val = spec.min + (spec.max - spec.min) * t;
            let r_lbl = radius * 0.81;
            let lx = cx + a.cos() * r_lbl - 16.0;
            let ly = cy + a.sin() * r_lbl - 7.0;
            ctx.text(
                lx,
                ly,
                32.0,
                14.0,
                format!("{val:.0}"),
                (radius * 0.105).clamp(8.0, 12.0),
                spec.tick_color,
            );
        }
    }

    if let Some(inner) = &spec.inner_scale {
        let imaj = inner.major_steps.max(2);
        let itotal = imaj * 4;
        for i in 0..=itotal {
            let t = i as f32 / itotal as f32;
            let a = dial_angle(t);
            let is_major = i % 4 == 0;
            let r_out = radius * 0.57;
            let r_in = if is_major { radius * 0.49 } else { radius * 0.53 };
            ctx.line(
                cx + a.cos() * r_in,
                cy + a.sin() * r_in,
                cx + a.cos() * r_out,
                cy + a.sin() * r_out,
                if is_major { 1.6 } else { 1.0 },
                inner.color,
            );
            if is_major {
                let val = inner.min + (inner.max - inner.min) * t;
                let r_lbl = radius * 0.39;
                ctx.text(
                    cx + a.cos() * r_lbl - 16.0,
                    cy + a.sin() * r_lbl - 6.0,
                    32.0,
                    12.0,
                    format!("{val:.0}"),
                    (radius * 0.092).clamp(7.5, 11.0),
                    inner.color,
                );
            }
        }
        ctx.text(
            cx - 24.0,
            cy + radius * 0.20,
            48.0,
            15.0,
            &inner.unit,
            (radius * 0.12).clamp(9.0, 13.0),
            inner.color,
        );
    }

    ctx.text(
        cx - 24.0,
        cy + radius * 0.36,
        48.0,
        15.0,
        &spec.unit,
        (radius * 0.12).clamp(9.0, 13.0),
        spec.tick_color,
    );

    // Counterweighted needle pointing to normalized value.
    let na = dial_angle(spec.normalized());
    let tail_r = radius * 0.24;
    let tip_r = radius * 0.70;
    ctx.line(
        cx - na.cos() * tail_r,
        cy - na.sin() * tail_r,
        cx + na.cos() * tip_r,
        cy + na.sin() * tip_r,
        (radius * 0.045).clamp(2.2, 4.5),
        spec.needle_color,
    );
    ctx.circle(cx, cy, radius * 0.11, Color::rgba(0.32, 0.34, 0.38, 1.0));
    ctx.circle(cx, cy, radius * 0.06, Color::rgba(0.76, 0.74, 0.68, 1.0));
}

/// Visual style of a music-software rotary dial (inspired by RC-20 / DAW plugin racks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicDialStyle {
    /// Dark recessed ring with glowing value sweep arc (e.g. `RATE`, `MIX`, `TONE`, `DUCK`).
    ArcRing,
    /// Large hardware macro knob with metallic cap, outer value arc, and radial pointer notch.
    HardwareKnob,
}

/// Configuration for a music-software rotary dial widget.
#[derive(Debug, Clone)]
pub struct MusicDialSpec {
    pub label: String,
    /// Normalized position in `0.0..=1.0`.
    pub value: f32,
    /// Default reset value (double-click or center detent).
    pub default_value: f32,
    /// If `true`, value arc radiates from 12-o'clock center (`0.5`) instead of bottom-left (`0.0`).
    pub bipolar: bool,
    pub accent: Color,
    pub style: MusicDialStyle,
    pub active: bool,
}

impl MusicDialSpec {
    #[must_use]
    pub fn arc(label: impl Into<String>, value: f32, accent: Color) -> Self {
        Self {
            label: label.into(),
            value: value.clamp(0.0, 1.0),
            default_value: 0.5,
            bipolar: false,
            accent,
            style: MusicDialStyle::ArcRing,
            active: true,
        }
    }

    #[must_use]
    pub fn hardware(label: impl Into<String>, value: f32, accent: Color) -> Self {
        Self {
            label: label.into(),
            value: value.clamp(0.0, 1.0),
            default_value: 0.0,
            bipolar: false,
            accent,
            style: MusicDialStyle::HardwareKnob,
            active: true,
        }
    }

    #[must_use]
    pub fn bipolar(mut self, bipolar: bool) -> Self {
        self.bipolar = bipolar;
        self
    }
}

fn paint_arc_polyline(
    ctx: &mut DrawCtx<'_>,
    center: (f32, f32),
    radius: f32,
    range: (f32, f32),
    width: f32,
    color: Color,
) {
    let (cx, cy) = center;
    let (t0, t1) = range;
    let (a0, a1) = if t0 <= t1 { (t0, t1) } else { (t1, t0) };
    let span = (a1 - a0).clamp(0.0, 1.0);
    if span < 1e-4 {
        return;
    }
    let segs = ((span * 36.0).ceil() as usize).max(2);
    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let t = a0 + span * (i as f32 / segs as f32);
        let a = dial_angle(t);
        pts.push((cx + a.cos() * radius, cy + a.sin() * radius));
    }
    ctx.polyline(&pts, width, color);
}

/// Paints a music-software rotary dial (`ArcRing` or `HardwareKnob`) into `ctx`.
pub fn paint_music_dial(ctx: &mut DrawCtx<'_>, spec: &MusicDialSpec) {
    let rect = ctx.rect;
    let cx = rect.width * 0.5;
    let label_h = 16.0;
    let cy = (rect.height - label_h) * 0.5;
    let radius = (rect.width.min(rect.height - label_h) * 0.5 - 4.0).max(14.0);
    let val = spec.value.clamp(0.0, 1.0);
    let (arc_start, arc_end) = if spec.bipolar { (0.5, val) } else { (0.0, val) };
    let active_col = if spec.active {
        spec.accent
    } else {
        Color::rgba(0.45, 0.47, 0.50, 0.7)
    };

    match spec.style {
        MusicDialStyle::ArcRing => {
            ctx.circle(cx, cy, radius * 0.92, Color::rgba(0.11, 0.12, 0.15, 1.0));
            paint_arc_polyline(
                ctx,
                (cx, cy),
                radius * 0.76,
                (0.0, 1.0),
                (radius * 0.18).clamp(2.5, 5.0),
                Color::rgba(0.22, 0.24, 0.28, 0.9),
            );
            paint_arc_polyline(
                ctx,
                (cx, cy),
                radius * 0.76,
                (arc_start, arc_end),
                (radius * 0.20).clamp(3.0, 5.5),
                active_col,
            );
            ctx.circle(cx, cy, radius * 0.52, Color::rgba(0.14, 0.15, 0.19, 1.0));
            let a = dial_angle(val);
            ctx.line(
                cx + a.cos() * radius * 0.18,
                cy + a.sin() * radius * 0.18,
                cx + a.cos() * radius * 0.48,
                cy + a.sin() * radius * 0.48,
                2.0,
                active_col,
            );
        }
        MusicDialStyle::HardwareKnob => {
            // Recessed dark collar + outer glowing value arc.
            ctx.circle(cx, cy, radius, Color::rgba(0.14, 0.15, 0.17, 1.0));
            paint_arc_polyline(
                ctx,
                (cx, cy),
                radius * 0.90,
                (0.0, 1.0),
                3.0,
                Color::rgba(0.24, 0.25, 0.28, 0.9),
            );
            paint_arc_polyline(ctx, (cx, cy), radius * 0.90, (arc_start, arc_end), 3.5, active_col);
            // Warm anodized metallic cap + bevel highlight.
            ctx.circle(cx, cy, radius * 0.76, Color::rgba(0.68, 0.65, 0.58, 1.0));
            ctx.circle(cx, cy, radius * 0.68, Color::rgba(0.80, 0.77, 0.70, 1.0));
            // Crisp dark pointer notch on the knob cap.
            let a = dial_angle(val);
            ctx.line(
                cx + a.cos() * radius * 0.15,
                cy + a.sin() * radius * 0.15,
                cx + a.cos() * radius * 0.66,
                cy + a.sin() * radius * 0.66,
                3.2,
                Color::rgba(0.18, 0.19, 0.22, 1.0),
            );
        }
    }

    ctx.text(
        0.0,
        rect.height - label_h,
        rect.width,
        label_h,
        &spec.label,
        10.5,
        Color::rgba(0.86, 0.87, 0.90, 0.92),
    );
}

/// Interactive music-software rotary dial: drag vertically or scroll mouse wheel to adjust `0.0..=1.0`.
pub fn music_dial_view(
    id: impl Into<String>,
    size_px: f32,
    spec: MusicDialSpec,
    mut on_change: impl FnMut(f32) + 'static,
) -> impl View {
    let w = size_px.max(48.0);
    let h = w + 16.0;
    let initial = spec.value.clamp(0.0, 1.0);
    let mut current = initial;
    interactive_canvas_view(
        id,
        w,
        h,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_music_dial(&mut ctx, &spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Drag { dy, .. } => {
                current = (current - dy * 0.005).clamp(0.0, 1.0);
                on_change(current);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                current = (current - dy * 0.0015).clamp(0.0, 1.0);
                on_change(current);
            }
            _ => {}
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{DisplayList, Rect};

    #[test]
    fn analog_dial_and_music_dials_emit_geometry() {
        let mut dl = DisplayList::new();
        let rect = Rect::new(0.0, 0.0, 200.0, 200.0);
        let spec = AnalogDialSpec {
            value: 150.0,
            ..AnalogDialSpec::default()
        };
        assert!((spec.normalized() - 0.5).abs() < 1e-5);
        {
            let mut ctx = DrawCtx::new(rect, &mut dl, None);
            paint_analog_dial(&mut ctx, &spec);
        }
        assert!(dl.commands.len() > 40, "expected ticks, labels, and needle");

        let mut dl2 = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 84.0, 100.0), &mut dl2, None);
            paint_music_dial(
                &mut ctx,
                &MusicDialSpec::arc("TONE", 0.72, Color::rgba(0.95, 0.58, 0.16, 1.0)).bipolar(true),
            );
            paint_music_dial(
                &mut ctx,
                &MusicDialSpec::hardware("DISTORT", 0.60, Color::rgba(0.55, 0.78, 0.96, 1.0)),
            );
        }
        assert!(dl2.commands.len() > 12);
    }
}
