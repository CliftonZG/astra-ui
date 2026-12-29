//! Avionics Artificial Horizon (PFD Attitude Indicator) & Radial Automotive/Turbine Gauges.

use crate::ui::{container, hstack};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// Primary Flight Display (PFD) attitude & flight telemetry state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttitudeState {
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub airspeed_kt: f32,
    pub altitude_ft: f32,
    pub heading_deg: f32,
}

impl Default for AttitudeState {
    fn default() -> Self {
        Self {
            pitch_deg: 2.5,
            roll_deg: -6.0,
            airspeed_kt: 245.0,
            altitude_ft: 12_400.0,
            heading_deg: 92.0,
        }
    }
}

/// Radial tachometer / pressure / temperature gauge configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct RadialGaugeSpec {
    pub label: String,
    pub unit: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub redline: f32,
    pub accent: Color,
}

impl RadialGaugeSpec {
    #[must_use]
    pub fn normalized(&self) -> f32 {
        let span = (self.max - self.min).max(0.001);
        ((self.value - self.min) / span).clamp(0.0, 1.0)
    }

    #[must_use]
    pub fn is_redline(&self) -> bool {
        self.value >= self.redline
    }
}

/// Paints an avionics Primary Flight Display artificial horizon onto `ctx`.
pub fn paint_artificial_horizon(
    ctx: &mut DrawCtx<'_>,
    att: &AttitudeState,
    _theme: &ThemeTokens,
) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    let cx = w * 0.5;
    let cy = h * 0.5;

    // Sky upper half, earth lower half (shifted by pitch).
    let pitch_px = (att.pitch_deg * 2.2).clamp(-h * 0.35, h * 0.35);
    let split_y = (cy + pitch_px).clamp(12.0, h - 12.0);
    ctx.clear(Color::rgba(0.10, 0.34, 0.62, 1.0), 10.0);
    ctx.rounded_rect(0.0, split_y, w, (h - split_y).max(0.0), 0.0, Color::rgba(0.38, 0.24, 0.12, 1.0));

    // Rolled horizon line & pitch ladder rungs.
    let rad = att.roll_deg.to_radians();
    let dx = rad.cos() * (w * 0.42);
    let dy = rad.sin() * (w * 0.42);
    ctx.line(cx - dx, split_y - dy, cx + dx, split_y + dy, 2.2, Color::WHITE);

    for rung in [-20_i32, -10, 10, 20] {
        let ry = split_y - rung as f32 * 2.2;
        if ry > 22.0 && ry < h - 22.0 {
            let rx = rad.cos() * 28.0;
            let rdy = rad.sin() * 28.0;
            ctx.line(cx - rx, ry - rdy, cx + rx, ry + rdy, 1.4, Color::rgba(0.95, 0.97, 1.0, 0.80));
        }
    }

    // Center aircraft boresight reticle.
    let gold = Color::rgba(1.0, 0.82, 0.22, 0.98);
    ctx.line(cx - 26.0, cy, cx - 8.0, cy, 3.0, gold);
    ctx.line(cx + 8.0, cy, cx + 26.0, cy, 3.0, gold);
    ctx.circle(cx, cy, 3.0, gold);

    // Side airspeed / altitude & top heading readouts.
    ctx.rounded_rect(6.0, cy - 14.0, 58.0, 26.0, 4.0, Color::rgba(0.05, 0.06, 0.09, 0.85));
    ctx.text(10.0, cy - 8.0, 52.0, 14.0, format!("{:.0} KT", att.airspeed_kt), 10.5, Color::WHITE);

    ctx.rounded_rect(w - 72.0, cy - 14.0, 66.0, 26.0, 4.0, Color::rgba(0.05, 0.06, 0.09, 0.85));
    ctx.text(w - 68.0, cy - 8.0, 60.0, 14.0, format!("{:.0} FT", att.altitude_ft), 10.5, Color::WHITE);

    ctx.rounded_rect(cx - 36.0, 6.0, 72.0, 20.0, 4.0, Color::rgba(0.05, 0.06, 0.09, 0.85));
    ctx.text(cx - 28.0, 9.0, 60.0, 14.0, format!("HDG {:03.0}°", att.heading_deg.rem_euclid(360.0)), 10.0, Color::WHITE);
}

/// Paints a 240-degree radial automotive / turbine instrument gauge onto `ctx`.
pub fn paint_radial_gauge(ctx: &mut DrawCtx<'_>, spec: &RadialGaugeSpec, _theme: &ThemeTokens) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.06, 0.07, 0.10, 1.0), 10.0);

    let cx = w * 0.5;
    let cy = h * 0.54;
    let r = (w.min(h) * 0.38).max(24.0);
    let start_deg = 150.0_f32;
    let sweep_deg = 240.0_f32;
    let red_frac = ((spec.redline - spec.min) / (spec.max - spec.min).max(0.001)).clamp(0.0, 1.0);

    // Tick marks around the 240-degree arc.
    for i in 0..=24 {
        let f = i as f32 / 24.0;
        let a = (start_deg + f * sweep_deg).to_radians();
        let inner = if i % 4 == 0 { r * 0.78 } else { r * 0.86 };
        let col = if f >= red_frac {
            Color::rgba(0.94, 0.26, 0.30, 0.95)
        } else {
            Color::rgba(0.68, 0.74, 0.82, 0.80)
        };
        ctx.line(cx + a.cos() * inner, cy + a.sin() * inner, cx + a.cos() * r, cy + a.sin() * r, if i % 4 == 0 { 2.0 } else { 1.1 }, col);
    }

    // Sweeping needle.
    let val_angle = (start_deg + spec.normalized() * sweep_deg).to_radians();
    let needle_col = if spec.is_redline() { Color::rgba(0.98, 0.28, 0.30, 1.0) } else { spec.accent };
    ctx.line(cx, cy, cx + val_angle.cos() * (r * 0.76), cy + val_angle.sin() * (r * 0.76), 2.6, needle_col);
    ctx.circle(cx, cy, 4.5, Color::WHITE);

    ctx.text(8.0, h - 34.0, w - 16.0, 14.0, format!("{:.1} {}", spec.value, spec.unit), 11.5, Color::WHITE);
    ctx.text(8.0, h - 18.0, w - 16.0, 14.0, &spec.label, 10.0, Color::rgba(0.64, 0.70, 0.78, 1.0));
}

/// Renders a compact telemetry status strip summarizing attitude and gauge health.
#[must_use]
pub fn telemetry_status_strip_view(
    att: &AttitudeState,
    gauges: &[RadialGaugeSpec],
    theme: &ThemeTokens,
) -> impl View {
    let any_redline = gauges.iter().any(RadialGaugeSpec::is_redline);
    let badge_bg = if any_redline {
        Color::rgba(0.68, 0.16, 0.20, 0.85)
    } else {
        Color::rgba(0.14, 0.44, 0.28, 0.85)
    };
    let status = if any_redline { "MASTER CAUTION: REDLINE" } else { "ALL SYSTEMS NOMINAL" };

    container(
        hstack(14.0)
            .push(container(Text::new(status).font_size(11.0)).pad(5.0).rounded(4.0).background(badge_bg))
            .push(Text::new(format!("Pitch: {:+.1}°  Roll: {:+.1}°", att.pitch_deg, att.roll_deg)).font_size(11.5))
            .push(Text::new(format!("IAS: {:.0} kt  ALT: {:.0} ft", att.airspeed_kt, att.altitude_ft)).font_size(11.5)),
    )
    .pad(8.0)
    .rounded(8.0)
    .background(theme.surface)
}
