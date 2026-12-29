//! Video Editor / Non-Linear Editor (NLE) Suite (DaVinci Resolve / Premiere / CapCut).
//!
//! Provides frame-accurate SMPTE timecodes, multi-track magnetic timelines with
//! video filmstrips & audio waveforms, razor split, ripple delete/trim, 3-way
//! Lift/Gamma/Gain color wheels, and a live RGB Parade waveform scope.

pub mod model;
pub mod ops;
pub mod render;
pub mod views;

pub use model::{ColorGrade, NleClip, NleTimeline, NleTrack, Timecode, TrackKind, TransitionKind};
pub use ops::{
    compute_rgb_parade, magnetic_snap_frame, razor_split_clip, ripple_delete_clip, ripple_trim_out,
};
pub use render::{
    hit_test_nle_timeline, paint_color_wheels, paint_nle_timeline, paint_rgb_scope, TimelineHit,
    RULER_HEIGHT, TRACK_HEADER_WIDTH,
};
pub use views::{nle_inspector_view, nle_transport_view};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::draw_ctx::DrawCtx;
    use astra_render::{DisplayList, Rect};
    use astra_style_layout::{Color, ThemeTokens};

    fn sample_timeline() -> NleTimeline {
        let mut tl = NleTimeline::new("Cut 01", 24.0);
        let mut v1 = NleTrack::new(1, "V1 Main", TrackKind::Video);
        v1.clips.push(NleClip::new(10, "A-Roll Intro", 0, 120, Color::rgba(0.24, 0.52, 0.92, 0.9)));
        v1.clips.push(NleClip::new(11, "B-Roll Lab", 120, 96, Color::rgba(0.32, 0.72, 0.62, 0.9)));
        let mut a1 = NleTrack::new(2, "A1 Music", TrackKind::Audio);
        let mut bed = NleClip::new(20, "Synth Score", 0, 216, Color::rgba(0.24, 0.68, 0.42, 0.8));
        bed.waveform_peaks = vec![0.2, 0.6, 0.9, 0.5, 0.7, 0.4, 0.8, 0.3];
        a1.clips.push(bed);
        tl.tracks.push(v1);
        tl.tracks.push(a1);
        tl
    }

    #[test]
    fn smpte_timecode_formatting() {
        assert_eq!(Timecode::new(0, 24.0).format_smpte(), "00:00:00:00");
        assert_eq!(Timecode::new(24 * 65 + 12, 24.0).format_smpte(), "00:01:05:12");
    }

    #[test]
    fn razor_split_and_ripple_delete_preserve_timeline_continuity() {
        let mut tl = sample_timeline();
        let right_id = razor_split_clip(&mut tl, 0, 50).expect("split should succeed");
        assert_eq!(tl.tracks[0].clips.len(), 3);
        assert_eq!(tl.tracks[0].clips[0].duration_frames, 50);
        assert_eq!(tl.tracks[0].clips[1].id, right_id);
        assert_eq!(tl.tracks[0].clips[1].start_frame, 50);
        assert_eq!(tl.tracks[0].clips[1].duration_frames, 70);

        // Ripple delete the first 50-frame clip -> downstream clips shift left by 50.
        assert!(ripple_delete_clip(&mut tl, 10));
        assert_eq!(tl.tracks[0].clips[0].start_frame, 0);
        assert_eq!(tl.tracks[0].clips[1].start_frame, 70);
    }

    #[test]
    fn magnetic_snap_and_color_grade_scope_work() {
        let tl = sample_timeline();
        assert_eq!(magnetic_snap_frame(&tl, 117, 6), 120);
        let warm = ColorGrade {
            gain: [1.3, 1.0, 0.8],
            contrast: 1.15,
            ..ColorGrade::default()
        };
        let parade = compute_rgb_parade(warm, 12, 16);
        assert_eq!(parade.len(), 16);
        assert!(parade[0][0] >= parade[0][2]);
    }

    #[test]
    fn timeline_wheels_and_scope_paint_cleanly() {
        let tl = sample_timeline();
        let rect = Rect::new(0.0, 0.0, 760.0, 240.0);
        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(rect, &mut dl, None);
            paint_nle_timeline(&mut ctx, &tl, &ThemeTokens::dark());
            paint_color_wheels(&mut ctx, tl.grade, &ThemeTokens::dark());
            paint_rgb_scope(&mut ctx, tl.grade, tl.playhead_frame);
        }
        assert!(!dl.commands.is_empty());
        let hit = hit_test_nle_timeline(&tl, TRACK_HEADER_WIDTH + 20.0, RULER_HEIGHT + 16.0, rect);
        assert_eq!(hit.and_then(|h| h.clip_id), Some(10));
    }
}
