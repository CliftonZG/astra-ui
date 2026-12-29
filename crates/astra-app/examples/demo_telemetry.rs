//! Live Demo: Real-Time Telemetry, Medical Waveforms & Avionics Instrument Cluster.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_telemetry`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_style_layout::ThemeTokens;
use std::cell::RefCell;
use std::rc::Rc;

fn seed_monitor() -> WaveformMonitorState {
    let mut ecg = WaveformChannel::new("ECG Lead II", "mV", Color::rgba(0.18, 0.92, 0.48, 1.0), 120, -0.45, 1.15);
    let mut spo2 = WaveformChannel::new("SpO2 Pleth", "%", Color::rgba(0.24, 0.76, 0.98, 1.0), 120, 90.0, 100.0);
    let mut resp = WaveformChannel::new("Resp CO2", "mmHg", Color::rgba(0.96, 0.78, 0.24, 1.0), 120, 0.0, 45.0);
    for i in 0..120 {
        let t = i as f32 / 30.0;
        ecg.push_sample(synthetic_ecg_sample(t));
        spo2.push_sample(97.5 + (t * std::f32::consts::TAU).sin() * 1.4);
        resp.push_sample(24.0 + (t * 2.4).sin() * 14.0);
    }
    WaveformMonitorState::new("Multi-Channel Phosphor Sweep Monitor (ECG / SpO2 / CO2)", vec![ecg, spo2, resp])
}

fn seed_gauges() -> Vec<RadialGaugeSpec> {
    vec![
        RadialGaugeSpec {
            label: "N1 Turbine".into(),
            unit: "%".into(),
            value: 84.0,
            min: 0.0,
            max: 110.0,
            redline: 96.0,
            accent: Color::rgba(0.24, 0.76, 0.98, 1.0),
        },
        RadialGaugeSpec {
            label: "EGT Temp".into(),
            unit: "°C".into(),
            value: 680.0,
            min: 200.0,
            max: 1000.0,
            redline: 860.0,
            accent: Color::rgba(0.96, 0.70, 0.22, 1.0),
        },
    ]
}

fn main() {
    let tick = signal(0_u64);
    let phase = signal(4.0_f32);
    let throttle = signal(72.0_f32);
    let monitor = Rc::new(RefCell::new(seed_monitor()));
    let att = Rc::new(RefCell::new(AttitudeState::default()));
    let gauges = Rc::new(RefCell::new(seed_gauges()));

    let cfg = AppConfig::default()
        .title("Astra UI — Real-Time Telemetry, Medical Waveforms & Instrument Cluster")
        .size(1160.0, 680.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let bump = move || tick.update(|n| *n += 1);

        let m_draw = Rc::clone(&monitor);
        let wave_canvas = canvas_view("telemetry_wave_canvas", 1100.0, 260.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_waveform_monitor(&mut ctx, &m_draw.borrow(), &ThemeTokens::dark());
        });

        let a_draw = Rc::clone(&att);
        let pfd_canvas = canvas_view("telemetry_pfd_canvas", 380.0, 230.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_artificial_horizon(&mut ctx, &a_draw.borrow(), &ThemeTokens::dark());
        });

        let g0_draw = Rc::clone(&gauges);
        let g0_canvas = canvas_view("telemetry_gauge_n1", 220.0, 230.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_radial_gauge(&mut ctx, &g0_draw.borrow()[0], &ThemeTokens::dark());
        });

        let g1_draw = Rc::clone(&gauges);
        let g1_canvas = canvas_view("telemetry_gauge_egt", 220.0, 230.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_radial_gauge(&mut ctx, &g1_draw.borrow()[1], &ThemeTokens::dark());
        });

        let toolbar = HStack::new(8.0)
            .push(button("Step Sweep (+6 samples)").style(ButtonStyle::Primary).on_click({
                let monitor = Rc::clone(&monitor);
                move || {
                    let mut p = phase.get();
                    let mut m = monitor.borrow_mut();
                    for _ in 0..6 {
                        p += 1.0 / 30.0;
                        m.channels[0].push_sample(synthetic_ecg_sample(p));
                        m.channels[1].push_sample(97.5 + (p * std::f32::consts::TAU).sin() * 1.4);
                        m.channels[2].push_sample(24.0 + (p * 2.4).sin() * 14.0);
                    }
                    phase.set(p);
                    bump();
                }
            }))
            .push(button("Pitch +3° / Roll -4°").style(ButtonStyle::Secondary).on_click({
                let att = Rc::clone(&att);
                move || {
                    let mut a = att.borrow_mut();
                    a.pitch_deg = (a.pitch_deg + 3.0).clamp(-20.0, 20.0);
                    a.roll_deg = (a.roll_deg - 4.0).clamp(-45.0, 45.0);
                    a.altitude_ft += 150.0;
                    bump();
                }
            }))
            .push(button("Throttle +8%").style(ButtonStyle::Secondary).on_click({
                let gauges = Rc::clone(&gauges);
                let att = Rc::clone(&att);
                move || {
                    let mut g = gauges.borrow_mut();
                    g[0].value = (g[0].value + 8.0).min(108.0);
                    g[1].value = (g[1].value + 65.0).min(980.0);
                    att.borrow_mut().airspeed_kt += 12.0;
                    bump();
                }
            }))
            .push(button("Reset Nominal").style(ButtonStyle::Secondary).on_click({
                let att = Rc::clone(&att);
                let gauges = Rc::clone(&gauges);
                move || {
                    *att.borrow_mut() = AttitudeState::default();
                    *gauges.borrow_mut() = seed_gauges();
                    bump();
                }
            }));

        {
            let th = throttle.get();
            let mut g = gauges.borrow_mut();
            g[0].value = th;
            g[1].value = 420.0 + (th / 108.0) * 560.0;
        }
        let instruments_row = HStack::new(14.0)
            .push(pfd_canvas)
            .push(g0_canvas)
            .push(g1_canvas);
        let throttle_bar = HStack::new(10.0)
            .push(txt!("Throttle {:.0}%", throttle.get()).font_size(11.5).muted())
            .push(slider_bind(throttle, 0.0, 108.0).width(220.0));

        container(
            VStack::new(10.0)
                .push(Text::new("Real-Time Telemetry, Medical Waveforms & Instrument Cluster").font_size(17.0))
                .push(toolbar)
                .push(throttle_bar)
                .push(telemetry_status_strip_view(&att.borrow(), &gauges.borrow(), &theme))
                .push(wave_canvas)
                .push(instruments_row),
        )
        .pad(14.0)
        .background(theme.background)
    });
}
