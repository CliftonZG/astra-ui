//! DAW (Ableton Live / Logic Pro / FL Studio) GUI components:
//! - Multi-Track Arrangement Timeline with clips, loop brace, and playhead
//! - Piano Roll MIDI Note Editor with velocity lane
//! - Channel Strip Mixer Console with segmented dB VU meters & Transport Bar

use crate::ui::{button, container, hstack, text, vstack};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};

/// Global DAW transport state (BPM, time signature, playhead, loop brace).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DawTransport {
    pub bpm: f32,
    pub numerator: u8,
    pub denominator: u8,
    pub playhead_beat: f32,
    pub loop_start_beat: f32,
    pub loop_end_beat: f32,
    pub playing: bool,
    pub recording: bool,
    pub loop_enabled: bool,
    pub metronome: bool,
}

impl Default for DawTransport {
    fn default() -> Self {
        Self {
            bpm: 124.0,
            numerator: 4,
            denominator: 4,
            playhead_beat: 0.0,
            loop_start_beat: 0.0,
            loop_end_beat: 16.0,
            playing: false,
            recording: false,
            loop_enabled: true,
            metronome: false,
        }
    }
}

/// Single audio or MIDI clip placed on a track lane.
#[derive(Debug, Clone)]
pub struct ArrangementClip {
    pub title: String,
    pub start_beat: f32,
    pub length_beats: f32,
    pub color: Color,
}

/// Track lane inside the multi-track arrangement & mixer console.
#[derive(Debug, Clone)]
pub struct DawTrack {
    pub name: String,
    pub color: Color,
    pub volume_db: f32,
    /// Pan in `-1.0` (Left) .. `+1.0` (Right).
    pub pan: f32,
    /// Normalized peak meter level `0.0..=1.0`.
    pub peak_level: f32,
    pub muted: bool,
    pub solo: bool,
    pub armed: bool,
    pub clips: Vec<ArrangementClip>,
    pub inserts: Vec<String>,
}

/// MIDI note inside a Piano Roll editor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MidiNote {
    /// MIDI pitch (`60` = C4).
    pub pitch: u8,
    pub start_beat: f32,
    pub duration_beats: f32,
    /// Velocity in `0..=127`.
    pub velocity: u8,
    pub selected: bool,
}

/// Paints a DAW Multi-Track Arrangement Timeline onto [`DrawCtx`].
pub fn paint_arrangement_timeline(
    ctx: &mut DrawCtx<'_>,
    tracks: &[DawTrack],
    transport: &DawTransport,
    visible_beats: f32,
    theme: &ThemeTokens,
) {
    ctx.clear(theme.background, 8.0);
    let header_w = 120.0;
    let lane_w = (ctx.rect.width - header_w - 8.0).max(40.0);
    let beats = visible_beats.max(1.0);
    let px_per_beat = lane_w / beats;

    // Loop brace highlight
    if transport.loop_enabled {
        let lx = header_w + transport.loop_start_beat * px_per_beat;
        let lw = ((transport.loop_end_beat - transport.loop_start_beat) * px_per_beat).max(4.0);
        ctx.rounded_rect(lx, 4.0, lw, 12.0, 3.0, Color::rgba(theme.accent.r, theme.accent.g, theme.accent.b, 0.45));
    }

    // Track lanes & clips
    for (idx, tr) in tracks.iter().enumerate() {
        let y = 24.0 + (idx as f32) * 38.0;
        ctx.rounded_rect(4.0, y, header_w - 8.0, 32.0, 6.0, theme.surface);
        ctx.text(10.0, y + 8.0, header_w - 20.0, 16.0, tr.name.clone(), 11.5, theme.foreground);
        ctx.hairline(header_w, y + 34.0, header_w + lane_w, y + 34.0, theme.surface);

        for clip in &tr.clips {
            let cx = header_w + clip.start_beat * px_per_beat;
            let cw = (clip.length_beats * px_per_beat).max(8.0);
            ctx.rounded_rect(cx, y + 2.0, cw, 28.0, 5.0, clip.color);
            ctx.text(cx + 6.0, y + 8.0, (cw - 10.0).max(8.0), 14.0, clip.title.clone(), 10.5, theme.foreground);
        }
    }

    // Playhead
    let px = header_w + transport.playhead_beat * px_per_beat;
    ctx.line(px, 0.0, px, ctx.rect.height, 2.0, Color::rgba(1.0, 0.92, 0.32, 1.0));
}

/// Paints a DAW Piano Roll MIDI editor (piano keys + note blocks + velocity lane).
pub fn paint_piano_roll(
    ctx: &mut DrawCtx<'_>,
    notes: &[MidiNote],
    lowest_pitch: u8,
    pitch_rows: u8,
    visible_beats: f32,
    theme: &ThemeTokens,
) {
    ctx.clear(theme.background, 8.0);
    let key_w = 42.0;
    let vel_h = 44.0;
    let roll_h = (ctx.rect.height - vel_h - 8.0).max(40.0);
    let roll_w = (ctx.rect.width - key_w - 8.0).max(40.0);
    let rows = pitch_rows.max(1) as f32;
    let row_h = roll_h / rows;
    let px_per_beat = roll_w / visible_beats.max(1.0);

    // Piano key strip
    for r in 0..pitch_rows {
        let pitch = lowest_pitch.saturating_add(pitch_rows - 1 - r);
        let is_black = matches!(pitch % 12, 1 | 3 | 6 | 8 | 10);
        let y = (r as f32) * row_h;
        let key_col = if is_black {
            Color::rgba(0.14, 0.15, 0.18, 1.0)
        } else {
            Color::rgba(0.88, 0.90, 0.94, 1.0)
        };
        ctx.rounded_rect(2.0, y, key_w - 4.0, (row_h - 1.0).max(2.0), 2.0, key_col);
    }

    // Notes + velocity stalks
    for n in notes {
        if n.pitch < lowest_pitch || n.pitch >= lowest_pitch.saturating_add(pitch_rows) {
            continue;
        }
        let r = (lowest_pitch + pitch_rows - 1 - n.pitch) as f32;
        let x = key_w + n.start_beat * px_per_beat;
        let y = r * row_h + 1.0;
        let w = (n.duration_beats * px_per_beat).max(6.0);
        let col = if n.selected {
            Color::rgba(1.0, 0.82, 0.25, 1.0)
        } else {
            theme.accent
        };
        ctx.rounded_rect(x, y, w, (row_h - 2.0).max(3.0), 3.0, col);

        // Velocity bar in bottom lane
        let vh = (n.velocity as f32 / 127.0) * (vel_h - 8.0);
        let vy_bottom = ctx.rect.height - 4.0;
        ctx.line(x + 3.0, vy_bottom, x + 3.0, vy_bottom - vh, 3.0, col);
    }
}

/// Paints a segmented green/yellow/red dB Peak VU Meter onto [`DrawCtx`].
pub fn paint_vu_meter(ctx: &mut DrawCtx<'_>, x: f32, y: f32, w: f32, h: f32, level: f32) {
    let segs = 12usize;
    let lit = ((level.clamp(0.0, 1.0) * segs as f32).round() as usize).min(segs);
    let seg_h = (h / segs as f32).max(2.0);
    for i in 0..segs {
        let ratio = (i as f32) / (segs as f32);
        let active = i < lit;
        let base = if ratio > 0.82 {
            Color::rgba(0.96, 0.24, 0.28, 1.0)
        } else if ratio > 0.62 {
            Color::rgba(0.98, 0.78, 0.20, 1.0)
        } else {
            Color::rgba(0.22, 0.84, 0.46, 1.0)
        };
        let col = if active { base } else { Color::rgba(base.r, base.g, base.b, 0.16) };
        let sy = y + h - ((i + 1) as f32) * seg_h;
        ctx.rounded_rect(x, sy, w, (seg_h - 2.0).max(1.0), 1.5, col);
    }
}

/// Renders the DAW Transport Bar + Channel Strip Mixer Console.
#[must_use]
pub fn daw_mixer_view(tracks: &[DawTrack], transport: &DawTransport, theme: &ThemeTokens) -> ViewNode {
    let bar = hstack(8.0)
        .push(button(if transport.playing { "Pause" } else { "Play" }).style(ButtonStyle::Primary))
        .push(button("Rec").style(if transport.recording { ButtonStyle::Destructive } else { ButtonStyle::Secondary }))
        .push(button("Loop").style(if transport.loop_enabled { ButtonStyle::Secondary } else { ButtonStyle::Ghost }))
        .push(text(format!("{:.1} BPM • {}/{}", transport.bpm, transport.numerator, transport.denominator)).font_size(12.5))
        .push(text(format!("Beat {:.2}", transport.playhead_beat)).font_size(12.0));

    let mut strips = hstack(10.0);
    for tr in tracks {
        let strip = vstack(6.0)
            .push(text(&tr.name).font_size(12.0))
            .push(text(format!("{:+.1} dB", tr.volume_db)).font_size(11.0))
            .push(text(format!("Pan {:+.2}", tr.pan)).font_size(10.5))
            .push(
                hstack(4.0)
                    .push(button("M").style(if tr.muted { ButtonStyle::Destructive } else { ButtonStyle::Ghost }))
                    .push(button("S").style(if tr.solo { ButtonStyle::Primary } else { ButtonStyle::Ghost })),
            );
        strips = strips.push(container(strip).pad(8.0).rounded(8.0).background(theme.surface));
    }

    let mut next_id = 1u64;
    container(vstack(10.0).push(bar).push(strips))
        .pad(10.0)
        .rounded(10.0)
        .background(theme.background)
        .into_node(&mut next_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{DisplayList, Rect};

    #[test]
    fn daw_arrangement_piano_roll_vu_meter_and_mixer() {
        let theme = ThemeTokens::dark();
        let transport = DawTransport { playhead_beat: 4.5, playing: true, ..DawTransport::default() };
        let tracks = vec![DawTrack {
            name: "Lead Synth".into(),
            color: Color::rgba(0.32, 0.56, 0.96, 1.0),
            volume_db: -3.2,
            pan: -0.15,
            peak_level: 0.78,
            muted: false,
            solo: true,
            armed: false,
            clips: vec![ArrangementClip {
                title: "Chorus Hook".into(),
                start_beat: 0.0,
                length_beats: 8.0,
                color: Color::rgba(0.32, 0.56, 0.96, 0.7),
            }],
            inserts: vec!["EQ8".into(), "OTT".into()],
        }];
        let notes = vec![
            MidiNote { pitch: 60, start_beat: 0.0, duration_beats: 1.0, velocity: 110, selected: true },
            MidiNote { pitch: 64, start_beat: 1.0, duration_beats: 1.5, velocity: 96, selected: false },
        ];

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 600.0, 240.0), &mut dl, None);
            paint_arrangement_timeline(&mut ctx, &tracks, &transport, 16.0, &theme);
            paint_piano_roll(&mut ctx, &notes, 56, 16, 8.0, &theme);
            paint_vu_meter(&mut ctx, 560.0, 20.0, 14.0, 120.0, 0.85);
        }
        assert!(!dl.is_empty());
        let _mixer = daw_mixer_view(&tracks, &transport, &theme);
    }
}
