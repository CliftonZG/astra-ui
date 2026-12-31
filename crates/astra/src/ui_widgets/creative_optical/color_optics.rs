//! Circular HSV hue wheel + SV picker and mechanical camera aperture iris / viewfinder dial.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::Color;
use astra_widgets::View;
use std::f32::consts::PI;

fn hsv_to_color(h_deg: f32, s: f32, v: f32) -> Color {
    let h = h_deg.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color::rgba(r + m, g + m, b + m, 1.0)
}

/// Visual configuration for a circular HSV hue wheel & inner saturation/value picker.
#[derive(Debug, Clone)]
pub struct HueWheelSpec {
    /// Hue in degrees `0.0..360.0`.
    pub hue_deg: f32,
    /// Saturation `0.0..=1.0`.
    pub sat: f32,
    /// Value / brightness `0.0..=1.0`.
    pub val: f32,
}

impl Default for HueWheelSpec {
    fn default() -> Self {
        Self {
            hue_deg: 210.0,
            sat: 0.78,
            val: 0.92,
        }
    }
}

/// Paints a segmented 360° hue ring with an inner saturation/value square and hex readout.
pub fn paint_hue_wheel(ctx: &mut DrawCtx<'_>, spec: &HueWheelSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.07, 0.08, 0.10, 1.0), 12.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.47;
    let r = (rect.width.min(rect.height) * 0.38).max(34.0);

    // 48-segment continuous rainbow hue ring.
    let segs = 48usize;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * PI * 2.0;
        let a1 = ((i + 1) as f32 / segs as f32) * PI * 2.0;
        let col = hsv_to_color((i as f32 / segs as f32) * 360.0, 1.0, 1.0);
        ctx.line(cx + a0.cos() * r, cy + a0.sin() * r, cx + a1.cos() * r, cy + a1.sin() * r, 11.0, col);
    }

    // Active hue indicator on ring.
    let h_ang = spec.hue_deg.rem_euclid(360.0).to_radians();
    ctx.circle(cx + h_ang.cos() * r, cy + h_ang.sin() * r, 7.0, Color::rgba(1.0, 1.0, 1.0, 1.0));
    ctx.circle(cx + h_ang.cos() * r, cy + h_ang.sin() * r, 4.5, hsv_to_color(spec.hue_deg, 1.0, 1.0));

    // Inner 6x6 sampled SV pad.
    let pad_s = r * 1.05;
    let x0 = cx - pad_s * 0.5;
    let y0 = cy - pad_s * 0.5;
    let cells = 6usize;
    let cw = pad_s / cells as f32;
    for ix in 0..cells {
        for iy in 0..cells {
            let s = (ix as f32 + 0.5) / cells as f32;
            let v = 1.0 - (iy as f32 + 0.5) / cells as f32;
            ctx.rounded_rect(x0 + ix as f32 * cw, y0 + iy as f32 * cw, cw + 0.5, cw + 0.5, 1.0, hsv_to_color(spec.hue_deg, s, v));
        }
    }

    // Active SV loupe reticle.
    let sx = x0 + spec.sat.clamp(0.0, 1.0) * pad_s;
    let sy = y0 + (1.0 - spec.val.clamp(0.0, 1.0)) * pad_s;
    ctx.circle(sx, sy, 6.0, Color::rgba(1.0, 1.0, 1.0, 0.95));
    ctx.circle(sx, sy, 3.8, hsv_to_color(spec.hue_deg, spec.sat, spec.val));

    // Bottom swatch + hex code.
    let picked = hsv_to_color(spec.hue_deg, spec.sat, spec.val);
    let hex = format!(
        "#{:02X}{:02X}{:02X}",
        (picked.r * 255.0).round() as u8,
        (picked.g * 255.0).round() as u8,
        (picked.b * 255.0).round() as u8
    );
    ctx.rounded_rect(12.0, rect.height - 19.0, 22.0, 12.0, 3.0, picked);
    ctx.text(38.0, rect.height - 20.0, rect.width - 50.0, 14.0, hex, 10.0, Color::rgba(0.90, 0.93, 0.97, 0.95));
}

/// Interactive HSV hue wheel: drag outer ring for hue, inner square for saturation/value.
pub fn hue_wheel_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: HueWheelSpec,
    mut on_change: impl FnMut(f32, f32, f32) + 'static,
) -> impl View {
    let mut hue = spec.hue_deg;
    let mut sat = spec.sat;
    let mut val = spec.val;
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_hue_wheel(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, y, rect, .. }
            | CanvasPointerEvent::Drag { x, y, rect, .. } => {
                let cx = rect.width * 0.5;
                let cy = rect.height * 0.47;
                let r = (rect.width.min(rect.height) * 0.38).max(34.0);
                let dist = (x - cx).hypot(y - cy);
                if dist >= r * 0.72 {
                    hue = (y - cy).atan2(x - cx).to_degrees().rem_euclid(360.0);
                } else {
                    let pad_s = r * 1.05;
                    sat = ((x - (cx - pad_s * 0.5)) / pad_s).clamp(0.0, 1.0);
                    val = (1.0 - (y - (cy - pad_s * 0.5)) / pad_s).clamp(0.0, 1.0);
                }
                on_change(hue, sat, val);
            }
            _ => {}
        },
    )
}

/// Visual configuration for a mechanical camera aperture iris & viewfinder dial.
#[derive(Debug, Clone)]
pub struct ApertureIrisSpec {
    /// Index into standard f-stop ladder `["f/1.4", "f/2.0", "f/2.8", "f/4.0", "f/5.6", "f/8.0", "f/11", "f/16"]`.
    pub stop_index: usize,
    pub accent: Color,
}

impl Default for ApertureIrisSpec {
    fn default() -> Self {
        Self {
            stop_index: 2,
            accent: Color::rgba(0.96, 0.72, 0.22, 1.0),
        }
    }
}

const F_STOPS: [&str; 8] = ["f/1.4", "f/2.0", "f/2.8", "f/4.0", "f/5.6", "f/8.0", "f/11", "f/16"];

/// Paints an 8-blade mechanical camera aperture iris with focus-peaking reticle and f-stop readout.
pub fn paint_aperture_iris(ctx: &mut DrawCtx<'_>, spec: &ApertureIrisSpec) {
    let rect = ctx.rect;
    ctx.clear(Color::rgba(0.06, 0.07, 0.09, 1.0), 12.0);

    let cx = rect.width * 0.5;
    let cy = rect.height * 0.48;
    let r = (rect.width.min(rect.height) * 0.37).max(32.0);
    let idx = spec.stop_index.min(F_STOPS.len() - 1);
    let openness = 1.0 - (idx as f32 / (F_STOPS.len() - 1) as f32) * 0.76;
    let inner_r = r * openness * 0.82;

    // Lens barrel bezel + dark optical chamber.
    ctx.circle(cx, cy, r + 4.0, Color::rgba(0.22, 0.24, 0.28, 1.0));
    ctx.circle(cx, cy, r, Color::rgba(0.11, 0.12, 0.15, 1.0));

    // 8 overlapping iris blades tangent to the opening circle.
    let blades = 8usize;
    let blade_col = Color::rgba(0.19, 0.21, 0.25, 1.0);
    let seam_col = Color::rgba(0.45, 0.50, 0.58, 0.55);
    for i in 0..blades {
        let a = (i as f32 / blades as f32) * PI * 2.0;
        let a_next = ((i + 1) as f32 / blades as f32) * PI * 2.0;
        let px0 = cx + a.cos() * r;
        let py0 = cy + a.sin() * r;
        let px1 = cx + (a_next + 0.35).cos() * inner_r;
        let py1 = cy + (a_next + 0.35).sin() * inner_r;
        ctx.line(px0, py0, px1, py1, (r - inner_r).max(6.0) * 0.42, blade_col);
        ctx.hairline(px0, py0, px1, py1, seam_col);
    }

    // Center optical aperture glass + focus peaking crosshair.
    ctx.circle(cx, cy, inner_r, Color::rgba(0.05, 0.10, 0.16, 1.0));
    ctx.hairline(cx - 8.0, cy, cx + 8.0, cy, Color::rgba(spec.accent.r, spec.accent.g, spec.accent.b, 0.75));
    ctx.hairline(cx, cy - 8.0, cx, cy + 8.0, Color::rgba(spec.accent.r, spec.accent.g, spec.accent.b, 0.75));

    ctx.text_center(0.0, rect.height - 18.0, rect.width, 15.0, F_STOPS[idx], 11.5, spec.accent);
}

/// Interactive camera aperture iris: click or scroll to step through standard f-stops.
pub fn aperture_iris_view(
    id: impl Into<String>,
    size: (f32, f32),
    spec: ApertureIrisSpec,
    mut on_stop: impl FnMut(usize) + 'static,
) -> impl View {
    let mut idx = spec.stop_index.min(F_STOPS.len() - 1);
    let paint_spec = spec.clone();
    interactive_canvas_view(
        id,
        size.0,
        size.1,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_aperture_iris(&mut ctx, &paint_spec);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { .. } => {
                idx = (idx + 1) % F_STOPS.len();
                on_stop(idx);
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                idx = if dy < 0.0 {
                    (idx + 1).min(F_STOPS.len() - 1)
                } else {
                    idx.saturating_sub(1)
                };
                on_stop(idx);
            }
            _ => {}
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::creative_optical::{
        paint_bezier_editor, paint_patchbay, BezierCurveSpec, PatchbaySpec,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn creative_optical_emit_geometry() {
        let mut dl = DisplayList::default();
        let rect = Rect { x: 0.0, y: 0.0, width: 240.0, height: 200.0 };
        let mut ctx = DrawCtx::new(rect, &mut dl, None);
        paint_patchbay(&mut ctx, &PatchbaySpec::default());
        paint_bezier_editor(&mut ctx, &BezierCurveSpec::default());
        paint_hue_wheel(&mut ctx, &HueWheelSpec::default());
        paint_aperture_iris(&mut ctx, &ApertureIrisSpec::default());
        assert!(dl.commands.len() >= 80);
    }
}
