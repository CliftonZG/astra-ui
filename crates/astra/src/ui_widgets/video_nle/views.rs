//! Declarative Astra UI chrome for Video NLE: SMPTE Transport Bar & Clip/Grade Inspector.

use super::model::NleTimeline;
use crate::ui::{container, hstack, vstack};
use astra_style_layout::ThemeTokens;
use astra_widgets::{Text, View, ViewExt};

/// Renders the NLE transport readout (SMPTE timecode, FPS, play state, snap badge).
#[must_use]
pub fn nle_transport_view(tl: &NleTimeline, theme: &ThemeTokens) -> impl View {
    let tc = tl.playhead_timecode().format_smpte();
    let state = if tl.playing { "PLAYING" } else { "PAUSED" };
    let snap = if tl.magnetic_snap { "SNAP: ON" } else { "SNAP: OFF" };

    container(
        hstack(14.0)
            .push(Text::new(&tl.title).font_size(13.5))
            .push(
                container(Text::new(tc).font_size(14.0))
                    .pad(6.0)
                    .rounded(6.0)
                    .background(theme.background),
            )
            .push(Text::new(format!("{:.0} fps", tl.fps)).font_size(12.0))
            .push(Text::new(state).font_size(12.0))
            .push(Text::new(snap).font_size(11.5)),
    )
    .pad(8.0)
    .rounded(8.0)
    .background(theme.surface)
}

/// Renders the NLE inspector panel for the active clip and active color grade.
#[must_use]
pub fn nle_inspector_view(tl: &NleTimeline, theme: &ThemeTokens) -> impl View {
    let mut col = vstack(6.0).push(Text::new("Clip & Grade Inspector").font_size(13.5));

    if let Some(clip) = tl.selected_clip_ref() {
        col = col
            .push(Text::new(format!("Clip: {} (#{})", clip.title, clip.id)).font_size(12.0))
            .push(Text::new(format!("In: {}f • Dur: {}f", clip.start_frame, clip.duration_frames)).font_size(11.5))
            .push(Text::new(format!("Speed: {:.2}x • Opacity: {:.0}%", clip.speed, clip.opacity * 100.0)).font_size(11.5))
            .push(Text::new(format!("Gain: {:.1} dB • Trans: {:?}", clip.gain_db, clip.transition_in)).font_size(11.5));
    } else {
        col = col.push(Text::new("Click a clip on the timeline to inspect").font_size(11.5));
    }

    let g = tl.grade;
    col = col
        .push(Text::new(format!("Contrast: {:.2} • Sat: {:.2}", g.contrast, g.saturation)).font_size(11.5))
        .push(Text::new(format!("Lift RGB: [{:.2}, {:.2}, {:.2}]", g.lift[0], g.lift[1], g.lift[2])).font_size(11.0))
        .push(Text::new(format!("Gain RGB: [{:.2}, {:.2}, {:.2}]", g.gain[0], g.gain[1], g.gain[2])).font_size(11.0));

    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
