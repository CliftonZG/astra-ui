//! Live Demo: Musical Instruments & Sequencer Metaphors
//! (TR-808 16-Step Drum Sequencer, Vinyl Turntable Platter & Tonearm,
//! Guitar Chord Fretboard, and Thermal Waterfall Spectrogram).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_music_sequencer`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra::ui_widgets::music_sequencer::{
    fretboard_view, paint_spectrogram, step_sequencer_view, vinyl_turntable_view, FretboardSpec,
    SpectrogramSpec, StepSequencerSpec, VinylTurntableSpec,
};
use astra_app::{run_app, AppConfig};
use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let steps = Rc::new(RefCell::new(StepSequencerSpec::default().steps));
    let playhead = signal(4_usize);
    let vinyl_pos = signal(0.35_f32);
    let chord_idx = signal(0_usize);
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Musical Instruments & Sequencers")
        .size(940.0, 560.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let chords: [(&str, [i8; 6]); 4] = [
            ("C MAJOR", [-1, 3, 2, 0, 1, 0]),
            ("G MAJOR", [3, 2, 0, 0, 0, 3]),
            ("A MINOR", [-1, 0, 2, 2, 1, 0]),
            ("D MAJOR", [-1, -1, 0, 2, 3, 2]),
        ];
        let (cname, cfrets) = chords[chord_idx.get() % chords.len()];

        let steps_cb = steps.clone();
        let seq = step_sequencer_view(
            "tr808_sequencer",
            (610.0, 178.0),
            StepSequencerSpec {
                steps: *steps.borrow(),
                playhead: playhead.get(),
                ..StepSequencerSpec::default()
            },
            move |r, c| {
                let mut s = steps_cb.borrow_mut();
                s[r][c] = !s[r][c];
                tick.set(tick.get() + 1);
            },
        );

        let vinyl = vinyl_turntable_view(
            "vinyl_turntable",
            (270.0, 178.0),
            VinylTurntableSpec {
                progress: vinyl_pos.get(),
                ..VinylTurntableSpec::default()
            },
            move |p| vinyl_pos.set(p),
        );

        let fret = fretboard_view(
            "guitar_fretboard",
            (220.0, 210.0),
            FretboardSpec {
                chord_name: cname.into(),
                frets: cfrets,
                ..FretboardSpec::default()
            },
            move || chord_idx.set(chord_idx.get() + 1),
        );

        let spectro = canvas_view("waterfall_spectrogram", 440.0, 210.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_spectrogram(&mut ctx, &SpectrogramSpec::default());
        });

        let step_btn = button("Step Playhead >>")
            .on_click(move || playhead.set((playhead.get() + 1) % 16))
            .background(Color::rgba(0.24, 0.16, 0.12, 1.0))
            .foreground(Color::rgba(0.98, 0.72, 0.28, 1.0));

        let status = format!(
            "Step {:02}/16  |  Vinyl {:.0}%  |  Chord: {}",
            (playhead.get() % 16) + 1,
            vinyl_pos.get() * 100.0,
            cname
        );

        VStack::new(16.0)
            .push(
                HStack::new(12.0)
                    .push(txt!("Musical Instruments & Sequencers").font_size(19.0).bold())
                    .push(spacer())
                    .push(txt!("{}", status).font_size(11.5).foreground(theme.accent)),
            )
            .push(
                HStack::new(16.0)
                    .push(seq)
                    .push(vinyl),
            )
            .push(
                HStack::new(16.0)
                    .push(fret)
                    .push(spectro)
                    .push(
                        VStack::new(10.0)
                            .push(txt!("Transport").font_size(14.0).bold())
                            .push(
                                txt!("Click 808 steps, scrub vinyl, or cycle chords.")
                                    .font_size(11.0)
                                    .foreground(Color::rgba(0.76, 0.80, 0.86, 1.0)),
                            )
                            .push(step_btn),
                    ),
            )
            .padding(20.0)
            .background(Color::rgba(0.04, 0.05, 0.07, 1.0))
            .fill_max_size()
    })
}
