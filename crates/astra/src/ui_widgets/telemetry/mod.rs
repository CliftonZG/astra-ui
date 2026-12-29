//! Real-Time Telemetry, Medical Waveforms & Avionics/Automotive Instrument Cluster Suite.

pub mod instruments;
pub mod waveform;

pub use instruments::{
    paint_artificial_horizon, paint_radial_gauge, telemetry_status_strip_view, AttitudeState,
    RadialGaugeSpec,
};
pub use waveform::{
    paint_waveform_monitor, synthetic_ecg_sample, WaveformChannel, WaveformMonitorState,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::draw_ctx::DrawCtx;
    use astra_render::{DisplayList, Rect};
    use astra_style_layout::{Color, ThemeTokens};

    #[test]
    fn waveform_ring_buffer_ecg_and_paint_work() {
        let mut ch = WaveformChannel::new("ECG II", "mV", Color::rgba(0.20, 0.90, 0.48, 1.0), 64, -0.5, 1.2);
        for i in 0..64 {
            ch.push_sample(synthetic_ecg_sample(i as f32 / 32.0));
        }
        assert!(ch.peak_to_peak() > 0.8);

        let monitor = WaveformMonitorState::new("ICU Bed #4 — Live Vitals", vec![ch]);
        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 640.0, 220.0), &mut dl, None);
            paint_waveform_monitor(&mut ctx, &monitor, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
    }

    #[test]
    fn artificial_horizon_and_radial_gauge_paint_work() {
        let att = AttitudeState::default();
        let gauge = RadialGaugeSpec {
            label: "N1 Turbine".into(),
            unit: "%".into(),
            value: 94.5,
            min: 0.0,
            max: 110.0,
            redline: 92.0,
            accent: Color::rgba(0.28, 0.72, 0.98, 1.0),
        };
        assert!(gauge.is_redline());

        let mut dl1 = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 260.0, 220.0), &mut dl1, None);
            paint_artificial_horizon(&mut ctx, &att, &ThemeTokens::dark());
        }
        assert!(!dl1.commands.is_empty());

        let mut dl2 = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 180.0, 180.0), &mut dl2, None);
            paint_radial_gauge(&mut ctx, &gauge, &ThemeTokens::dark());
        }
        assert!(!dl2.commands.is_empty());

        let _ = telemetry_status_strip_view(&att, &[gauge], &ThemeTokens::dark());
    }
}
