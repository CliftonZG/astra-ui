//! Live Demo: Audio Recorder & Scrubbable Bar Waveform.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_audio_recorder`

use astra::prelude::*;
use astra::ui_widgets::audio_recorder::{
    paint_audio_waveform, AudioRecorderState, AudioWaveformStyle, RecorderPhase,
};
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let recorder = Rc::new(RefCell::new({
        let mut st = AudioRecorderState::new(120);
        // Seed a realistic initial clip so the waveform is visible immediately.
        st.start();
        for i in 0..48 {
            let t = i as f32 * 0.22;
            let amp = (0.25 + 0.65 * (t.sin().abs() * (t * 0.37).cos().abs())).clamp(0.08, 0.95);
            st.push_peak(amp, 0.05);
        }
        st.stop();
        st.progress = 0.35;
        st
    }));
    let trim_start = signal(0.0_f32);
    let trim_end = signal(1.0_f32);
    let phase_tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Audio Recorder & Waveform Demo")
        .size(760.0, 360.0);

    run_app(cfg, move || {
        let _ = phase_tick.get();
        let theme = ThemeTokens::dark();
        let t0 = trim_start.get().min(trim_end.get() - 0.05).max(0.0);
        let t1 = trim_end.get().max(t0 + 0.05).min(1.0);
        recorder.borrow_mut().trim_start = t0;
        recorder.borrow_mut().trim_end = t1;

        let rec_draw = Rc::clone(&recorder);
        let rec_in = Rc::clone(&recorder);
        let wave_canvas = interactive_canvas_view(
            "audio_waveform_live",
            712.0,
            132.0,
            move |rect, dl| {
                let st = rec_draw.borrow();
                let mut ctx = DrawCtx::new(rect, dl, None);
                ctx.clear(Color::rgba(0.07, 0.08, 0.11, 1.0), 10.0);
                paint_audio_waveform(
                    &mut ctx,
                    &st.peaks,
                    st.progress,
                    (st.trim_start, st.trim_end),
                    AudioWaveformStyle::from_theme(&ThemeTokens::dark()),
                );
            },
            move |ev| {
                if let CanvasPointerEvent::Down { x, rect, .. }
                | CanvasPointerEvent::Drag { x, rect, .. } = ev
                {
                    let frac = (x / rect.width.max(1.0)).clamp(0.0, 1.0);
                    rec_in.borrow_mut().set_progress(frac);
                    phase_tick.update(|n| *n += 1);
                }
            },
        );

        let cur_phase = recorder.borrow().phase;
        let elapsed = recorder.borrow().formatted_elapsed();
        let rms = recorder.borrow().rms_level;

        let controls = HStack::new(8.0)
            .push(
                button(if cur_phase == RecorderPhase::Recording {
                    "Stop"
                } else {
                    "Record"
                })
                .style(if cur_phase == RecorderPhase::Recording {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Destructive
                })
                .on_click({
                    let rec = Rc::clone(&recorder);
                    move || {
                        let mut st = rec.borrow_mut();
                        if st.phase == RecorderPhase::Recording {
                            st.stop();
                        } else {
                            st.start();
                            st.push_peak(0.55, 0.1);
                        }
                        phase_tick.update(|n| *n += 1);
                    }
                }),
            )
            .push(
                button("Sample Burst (+12)")
                    .style(ButtonStyle::Secondary)
                    .on_click({
                        let rec = Rc::clone(&recorder);
                        move || {
                            let mut st = rec.borrow_mut();
                            if st.phase != RecorderPhase::Recording {
                                st.start();
                            }
                            let base = st.peaks.len() as f32;
                            for i in 0..12 {
                                let t = (base + i as f32) * 0.35;
                                st.push_peak(0.18 + 0.78 * t.sin().abs(), 0.05);
                            }
                            phase_tick.update(|n| *n += 1);
                        }
                    }),
            )
            .push(button("Discard").style(ButtonStyle::Ghost).on_click({
                let rec = Rc::clone(&recorder);
                move || {
                    rec.borrow_mut().reset();
                    phase_tick.update(|n| *n += 1);
                }
            }));

        VStack::new(12.0)
            .push(
                HStack::new(12.0)
                    .push(txt!("Audio Recorder").font_size(18.0).bold())
                    .push(txt!("{}", cur_phase.label()).font_size(12.5).muted())
                    .push(txt!("{elapsed}").font_size(13.0)),
            )
            .push(wave_canvas)
            .push(progress_bar(rms).fill_width())
            .push(controls)
            .push(
                HStack::new(12.0)
                    .push(txt!("Trim {:.0}%–{:.0}%", t0 * 100.0, t1 * 100.0).font_size(11.5).muted())
                    .push(slider_bind(trim_start, 0.0, 0.9).width(160.0))
                    .push(slider_bind(trim_end, 0.1, 1.0).width(160.0)),
            )
            .pad(20.0)
            .background(theme.background)
    });
}
