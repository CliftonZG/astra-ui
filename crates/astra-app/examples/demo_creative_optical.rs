//! Live Demo: Creative, Optical & Modular Synthesis Metaphors
//! (Modular Synth Patchbay, Interactive Cubic-Bezier Easing Editor,
//! HSV Hue Wheel & SV Picker, and Mechanical Camera Aperture Iris).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_creative_optical`

use astra::prelude::*;
use astra::ui_widgets::creative_optical::{
    aperture_iris_view, bezier_editor_view, hue_wheel_view, patchbay_view, ApertureIrisSpec,
    BezierCurveSpec, HueWheelSpec, PatchCable, PatchbaySpec,
};
use astra_app::{run_app, AppConfig};
use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let cables = Rc::new(RefCell::new(PatchbaySpec::default().cables));
    let armed_out = signal(Option::<usize>::None);
    let p1 = signal((0.22_f32, 0.85_f32));
    let p2 = signal((0.68_f32, 0.12_f32));
    let preview_t = signal(0.45_f32);
    let hue = signal(210.0_f32);
    let sat = signal(0.78_f32);
    let val = signal(0.92_f32);
    let f_stop = signal(2_usize);
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Creative, Optical & Modular Synthesis")
        .size(920.0, 560.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let palette = [
            Color::rgba(0.98, 0.42, 0.22, 1.0),
            Color::rgba(0.24, 0.84, 0.96, 1.0),
            Color::rgba(0.96, 0.80, 0.20, 1.0),
            Color::rgba(0.76, 0.44, 0.98, 1.0),
        ];

        let cables_for_cb = cables.clone();
        let patchbay = patchbay_view(
            "modular_patchbay",
            (360.0, 190.0),
            PatchbaySpec {
                cables: cables.borrow().clone(),
                armed_out: armed_out.get(),
                ..PatchbaySpec::default()
            },
            move |is_out, idx| {
                if is_out {
                    armed_out.set(Some(idx));
                } else if let Some(out_idx) = armed_out.get() {
                    let mut list = cables_for_cb.borrow_mut();
                    if let Some(pos) = list.iter().position(|c| c.out_idx == out_idx && c.in_idx == idx) {
                        list.remove(pos);
                    } else {
                        list.push(PatchCable {
                            out_idx,
                            in_idx: idx,
                            color: palette[out_idx % palette.len()],
                        });
                    }
                    armed_out.set(None);
                    tick.set(tick.get() + 1);
                }
            },
        );

        let bezier = bezier_editor_view(
            "bezier_easing",
            (240.0, 190.0),
            BezierCurveSpec {
                p1: p1.get(),
                p2: p2.get(),
                preview_t: preview_t.get(),
                ..BezierCurveSpec::default()
            },
            move |np1, np2| {
                p1.set(np1);
                p2.set(np2);
            },
        );

        let hue_wheel = hue_wheel_view(
            "hsv_hue_wheel",
            (210.0, 210.0),
            HueWheelSpec {
                hue_deg: hue.get(),
                sat: sat.get(),
                val: val.get(),
            },
            move |h, s, v| {
                hue.set(h);
                sat.set(s);
                val.set(v);
            },
        );

        let iris = aperture_iris_view(
            "camera_iris",
            (210.0, 210.0),
            ApertureIrisSpec {
                stop_index: f_stop.get(),
                ..ApertureIrisSpec::default()
            },
            move |idx| f_stop.set(idx),
        );

        let step_preview_btn = button("Step Curve Dot")
            .on_click(move || preview_t.set((preview_t.get() + 0.15) % 1.0))
            .background(Color::rgba(0.16, 0.20, 0.26, 1.0))
            .foreground(Color::rgba(0.94, 0.96, 0.99, 1.0));

        let status = format!(
            "Cables: {}  |  Hue {:.0}°  |  f-stop #{}  |  Bezier t={:.2}",
            cables.borrow().len(),
            hue.get(),
            f_stop.get() + 1,
            preview_t.get()
        );

        VStack::new(16.0)
            .push(
                HStack::new(12.0)
                    .push(txt!("Creative, Optical & Modular Synthesis").font_size(19.0).bold())
                    .push(spacer())
                    .push(txt!("{}", status).font_size(11.5).foreground(theme.accent)),
            )
            .push(
                HStack::new(16.0)
                    .push(patchbay)
                    .push(bezier),
            )
            .push(
                HStack::new(16.0)
                    .push(hue_wheel)
                    .push(iris)
                    .push(
                        VStack::new(10.0)
                            .push(txt!("Patch, Curve & Optics").font_size(14.0).bold())
                            .push(
                                txt!("Click OUT -> IN jacks to patch cables.")
                                    .font_size(11.5)
                                    .foreground(Color::rgba(0.76, 0.80, 0.86, 1.0)),
                            )
                            .push(
                                txt!("Drag bezier handles, HSV wheel, or iris.")
                                    .font_size(11.5)
                                    .foreground(Color::rgba(0.76, 0.80, 0.86, 1.0)),
                            )
                            .push(step_preview_btn),
                    ),
            )
            .padding(20.0)
            .background(Color::rgba(0.04, 0.05, 0.07, 1.0))
            .fill_max_size()
    })
}
