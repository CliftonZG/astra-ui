//! Live Demo: Physical Hardware & Audio/Studio Metaphors
//! (Motorized Channel Faders, Segmented LED & Analog VU Meters, 7-Segment & Flip Clock,
//! Bat-Handle Toggle, MPC Pads, DIP Switch Bank, and Pitch/Mod Wheels).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_studio_hardware`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra::ui_widgets::studio_hardware::{
    bat_toggle_view, channel_fader_view, dip_switch_bank_view, mod_wheel_view, pad_grid_view,
    paint_analog_vu_meter, paint_flip_clock, paint_led_meter, paint_seven_segment_display,
    AnalogVuSpec, ChannelFaderSpec, LedMeterSpec,
};
use astra_app::{run_app, AppConfig};
use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let ch1 = signal(0.75_f32);
    let ch2 = signal(0.62_f32);
    let ch3 = signal(0.82_f32);
    let master = signal(0.78_f32);
    let power_on = signal(true);
    let pitch = signal(0.50_f32);
    let mod_w = signal(0.35_f32);
    let pads = Rc::new(RefCell::new(vec![0.85, 0.20, 0.60, 0.0, 0.0, 0.75, 0.15, 0.92]));
    let dips = Rc::new(RefCell::new(vec![true, false, true, true, false, true]));
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Physical Hardware & Audio/Studio Metaphors")
        .size(1060.0, 620.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let pwr = power_on.get();
        let master_lvl = if pwr { master.get() } else { 0.0 };

        let mixer_row = HStack::new(10.0)
            .push(channel_fader_view(
                "fader_ch1",
                (92.0, 230.0),
                ChannelFaderSpec {
                    label: "DRUMS".into(),
                    value: ch1.get(),
                    meter_lr: (ch1.get() * 0.92, ch1.get() * 0.88),
                    peak_hold: (ch1.get() + 0.08).min(1.0),
                    muted: !pwr,
                    ..ChannelFaderSpec::default()
                },
                move |v| ch1.set(v),
            ))
            .push(channel_fader_view(
                "fader_ch2",
                (92.0, 230.0),
                ChannelFaderSpec {
                    label: "BASS".into(),
                    value: ch2.get(),
                    meter_lr: (ch2.get() * 0.85, ch2.get() * 0.82),
                    peak_hold: (ch2.get() + 0.10).min(1.0),
                    muted: !pwr,
                    ..ChannelFaderSpec::default()
                },
                move |v| ch2.set(v),
            ))
            .push(channel_fader_view(
                "fader_ch3",
                (92.0, 230.0),
                ChannelFaderSpec {
                    label: "SYNTH".into(),
                    value: ch3.get(),
                    meter_lr: (ch3.get() * 0.94, ch3.get() * 0.90),
                    peak_hold: (ch3.get() + 0.06).min(1.0),
                    muted: !pwr,
                    ..ChannelFaderSpec::default()
                },
                move |v| ch3.set(v),
            ))
            .push(channel_fader_view(
                "fader_master",
                (92.0, 230.0),
                ChannelFaderSpec {
                    label: "MASTER".into(),
                    value: master.get(),
                    meter_lr: (master_lvl * 0.95, master_lvl * 0.91),
                    peak_hold: (master_lvl + 0.05).min(1.0),
                    muted: !pwr,
                    accent: Color::rgba(0.96, 0.62, 0.18, 1.0),
                },
                move |v| master.set(v),
            ));

        let led_meter = canvas_view("led_meter_live", 34.0, 230.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_led_meter(
                &mut ctx,
                LedMeterSpec {
                    level: master_lvl * 0.9,
                    peak_hold: (master_lvl * 0.96).min(1.0),
                    segments: 18,
                },
            );
        });

        let vu_canvas = canvas_view("analog_vu_live", 240.0, 125.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_analog_vu_meter(
                &mut ctx,
                &AnalogVuSpec {
                    level: master_lvl * 0.88,
                    label: "VU".into(),
                },
            );
        });

        let bpm_text = format!("{:03.0}.0", 80.0 + mod_w.get() * 100.0);
        let seg_canvas = canvas_view("seven_seg_live", 180.0, 62.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_seven_segment_display(&mut ctx, &bpm_text, Color::rgba(0.98, 0.34, 0.24, 1.0));
        });

        let flip_canvas = canvas_view("flip_clock_live", 240.0, 74.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_flip_clock(&mut ctx, &["12", "48", "09"]);
        });

        let pads_ref = Rc::clone(&pads);
        let pad_grid = pad_grid_view(
            "mpc_pads_live",
            (320.0, 140.0),
            (2, 4),
            pads.borrow().clone(),
            Color::rgba(0.96, 0.56, 0.16, 1.0),
            move |idx| {
                let mut v = pads_ref.borrow_mut();
                if let Some(slot) = v.get_mut(idx) {
                    *slot = if *slot > 0.5 { 0.1 } else { 0.95 };
                }
                tick.update(|n| *n += 1);
            },
        );

        let dips_ref = Rc::clone(&dips);
        let dip_bank = dip_switch_bank_view(
            "dip_bank_live",
            (170.0, 64.0),
            dips.borrow().clone(),
            move |idx| {
                let mut v = dips_ref.borrow_mut();
                if let Some(slot) = v.get_mut(idx) {
                    *slot = !*slot;
                }
                tick.update(|n| *n += 1);
            },
        );

        let hardware_row = HStack::new(14.0)
            .push(bat_toggle_view(
                "power_toggle",
                pwr,
                "POWER",
                Color::rgba(0.24, 0.92, 0.48, 1.0),
                move || power_on.update(|b| *b = !*b),
            ))
            .push(mod_wheel_view(
                "pitch_wheel",
                pitch.get(),
                "PITCH",
                Color::rgba(0.32, 0.76, 0.98, 1.0),
                true,
                move |v| pitch.set(v),
            ))
            .push(mod_wheel_view(
                "mod_wheel",
                mod_w.get(),
                "MOD",
                Color::rgba(0.96, 0.62, 0.18, 1.0),
                false,
                move |v| mod_w.set(v),
            ))
            .push(VStack::new(8.0).push(txt!("DIP Bank").font_size(11.5).muted()).push(dip_bank));

        let left_col = VStack::new(12.0)
            .push(txt!("Motorized Channel Faders + Stereo LED Meter").font_size(13.5).semibold())
            .push(HStack::new(12.0).push(mixer_row).push(led_meter))
            .push(txt!("Hardware Controls (Toggle, Pitch/Mod Wheels, DIP Bank)").font_size(13.5).semibold())
            .push(hardware_row);

        let right_col = VStack::new(12.0)
            .push(txt!("Vintage Analog VU Meter").font_size(13.5).semibold())
            .push(vu_canvas)
            .push(txt!("7-Segment BPM & Mechanical Flip-Clock").font_size(13.5).semibold())
            .push(HStack::new(12.0).push(seg_canvas).push(flip_canvas))
            .push(txt!("Illuminated MPC Velocity Pads (Click pads)").font_size(13.5).semibold())
            .push(pad_grid);

        VStack::new(14.0)
            .push(txt!("Physical Hardware & Audio/Studio Metaphors").font_size(19.0).bold())
            .push(HStack::new(24.0).push(left_col).push(right_col))
            .pad(20.0)
            .background(theme.background)
    });
}
