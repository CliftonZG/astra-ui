//! Live Demo: DaVinci Resolve / Premiere-class Video Editor (NLE).
//!
//! Click/drag on the timeline to scrub the playhead or select clips, run Razor
//! Split & Ripple Delete, zoom the sequence, and adjust 3-way Color Grading
//! while watching the Color Wheels and RGB Parade Scope update live.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_video_nle`

use astra::prelude::*;
use astra::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_style_layout::{Color, ThemeTokens};
use std::cell::RefCell;
use std::rc::Rc;

fn seed_timeline() -> NleTimeline {
    let mut tl = NleTimeline::new("Astra Launch Film (24fps)", 24.0);
    tl.playhead_frame = 72;
    tl.in_marker = Some(24);
    tl.out_marker = Some(260);

    let mut t_title = NleTrack::new(1, "T1 Titles", TrackKind::Title);
    t_title.clips.push(NleClip::new(
        10,
        "Intro Lower Third",
        16,
        96,
        Color::rgba(0.62, 0.36, 0.88, 0.88),
    ));

    let mut v1 = NleTrack::new(2, "V1 Footage", TrackKind::Video);
    let mut c1 = NleClip::new(11, "A-Roll Studio.mov", 0, 140, Color::rgba(0.24, 0.54, 0.94, 0.90));
    c1.transition_in = TransitionKind::CrossDissolve;
    let mut c2 = NleClip::new(12, "B-Roll Shader.mov", 140, 110, Color::rgba(0.28, 0.68, 0.78, 0.90));
    c2.transition_in = TransitionKind::CrossDissolve;
    let c3 = NleClip::new(13, "Outro Logo.mov", 250, 90, Color::rgba(0.38, 0.46, 0.86, 0.90));
    v1.clips.extend([c1, c2, c3]);

    let mut a1 = NleTrack::new(3, "A1 Score", TrackKind::Audio);
    let mut score = NleClip::new(21, "Synth_Bed_Master.wav", 0, 340, Color::rgba(0.20, 0.64, 0.44, 0.86));
    score.waveform_peaks = (0..48)
        .map(|i| 0.25 + 0.65 * ((i as f32 * 0.45).sin().abs()))
        .collect();
    a1.clips.push(score);

    tl.tracks.extend([t_title, v1, a1]);
    tl.selected_clip = Some(11);
    tl
}

fn main() {
    let tl = Rc::new(RefCell::new(seed_timeline()));
    let sat = signal(1.0_f32);
    let contrast = signal(1.0_f32);
    let status = signal("Click/drag timeline to scrub playhead or select clips • Use Razor Split & Grade presets".to_string());
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Video Editor (NLE) & Color Grading Suite")
        .size(1120.0, 680.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let tl_draw = Rc::clone(&tl);
        let tl_in = Rc::clone(&tl);
        let grade_now = tl.borrow().grade;
        let playhead_now = tl.borrow().playhead_frame;

        let timeline_canvas = interactive_canvas_view(
            "nle_live_timeline",
            1060.0,
            220.0,
            move |rect, dl| {
                let mut ctx = DrawCtx::new(rect, dl, None);
                paint_nle_timeline(&mut ctx, &tl_draw.borrow(), &ThemeTokens::dark());
            },
            move |ev| {
                let mut t = tl_in.borrow_mut();
                match ev {
                    CanvasPointerEvent::Down { x, y, rect }
                    | CanvasPointerEvent::Drag { x, y, rect, .. } => {
                        if let Some(hit) = hit_test_nle_timeline(&t, x, y, rect) {
                            t.playhead_frame = magnetic_snap_frame(&t, hit.frame, 4);
                            if let Some(cid) = hit.clip_id {
                                t.selected_clip = Some(cid);
                                status.set(format!(
                                    "Scrubbed to {} • Selected clip #{cid}",
                                    t.playhead_timecode().format_smpte()
                                ));
                            }
                            tick.update(|n| *n += 1);
                        }
                    }
                    CanvasPointerEvent::Wheel { dy, .. } => {
                        let factor = if dy > 0.0 { 0.88 } else { 1.14 };
                        t.zoom_px_per_frame = (t.zoom_px_per_frame * factor).clamp(0.6, 8.0);
                        tick.update(|n| *n += 1);
                    }
                    _ => {}
                }
            },
        );

        let wheels_canvas = canvas_view("nle_live_wheels", 440.0, 175.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_color_wheels(&mut ctx, grade_now, &ThemeTokens::dark());
        });

        let scope_canvas = canvas_view("nle_live_scope", 320.0, 175.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_rgb_scope(&mut ctx, grade_now, playhead_now);
        });

        let edit_bar = HStack::new(8.0)
            .push(button("Razor Split (V1)").style(ButtonStyle::Primary).on_click({
                let tl = Rc::clone(&tl);
                move || {
                    let mut t = tl.borrow_mut();
                    let f = t.playhead_frame;
                    if let Some(id) = razor_split_clip(&mut t, 1, f) {
                        status.set(format!("Razor split V1 at frame {f} → new clip #{id}"));
                    } else {
                        status.set("Move playhead inside a V1 clip to razor split".into());
                    }
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Ripple Delete").style(ButtonStyle::Secondary).on_click({
                let tl = Rc::clone(&tl);
                move || {
                    let mut t = tl.borrow_mut();
                    if let Some(id) = t.selected_clip {
                        if ripple_delete_clip(&mut t, id) {
                            status.set(format!("Ripple-deleted clip #{id} and closed gap"));
                        }
                    }
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Step +12f").style(ButtonStyle::Secondary).on_click({
                let tl = Rc::clone(&tl);
                move || {
                    tl.borrow_mut().playhead_frame += 12;
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Warm Film Grade").style(ButtonStyle::Ghost).on_click({
                let tl = Rc::clone(&tl);
                move || {
                    tl.borrow_mut().grade = ColorGrade {
                        lift: [-0.04, -0.01, 0.05],
                        gamma: [0.06, 0.02, -0.04],
                        gain: [1.18, 1.04, 0.86],
                        contrast: 1.18,
                        saturation: 1.22,
                    };
                    status.set("Applied Teal-Orange Warm Film grade → RGB Parade updated".into());
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Reset Grade").style(ButtonStyle::Ghost).on_click({
                let tl = Rc::clone(&tl);
                move || {
                    tl.borrow_mut().grade = ColorGrade::default();
                    status.set("Reset 3-way color grade to neutral".into());
                    tick.update(|n| *n += 1);
                }
            }));

        {
            let mut t_mut = tl.borrow_mut();
            t_mut.grade.saturation = sat.get();
            t_mut.grade.contrast = contrast.get();
        }
        let t_ref = tl.borrow();
        let transport = nle_transport_view(&t_ref, &theme);
        let inspector = nle_inspector_view(&t_ref, &theme);

        VStack::new(10.0)
            .push(transport)
            .push(edit_bar)
            .push(
                HStack::new(14.0)
                    .push(txt!("Saturation {:.2}", sat.get()).font_size(11.5).muted())
                    .push(slider_bind(sat, 0.0, 2.0).width(150.0))
                    .push(txt!("Contrast {:.2}", contrast.get()).font_size(11.5).muted())
                    .push(slider_bind(contrast, 0.5, 1.8).width(150.0)),
            )
            .push(HStack::new(12.0).push(wheels_canvas).push(scope_canvas).push(inspector))
            .push(timeline_canvas)
            .push(Text::new(status.get()).font_size(12.0))
            .pad(16.0)
    });
}
