//! Non-linear video editing operations: razor split, ripple delete, ripple trim,
//! magnetic snapping, and graded RGB Parade scope sampling.

use super::model::{ColorGrade, NleClip, NleTimeline};

/// Splits the clip under `frame` on `track_idx` into two contiguous clips.
/// Returns the newly created right-hand clip ID if a split occurred.
pub fn razor_split_clip(timeline: &mut NleTimeline, track_idx: usize, frame: i64) -> Option<u64> {
    let new_id = timeline.next_clip_id;
    let track = timeline.tracks.get_mut(track_idx)?;
    if track.locked {
        return None;
    }
    let pos = track
        .clips
        .iter()
        .position(|c| frame > c.start_frame && frame < c.end_frame())?;

    let orig = &mut track.clips[pos];
    let left_dur = frame - orig.start_frame;
    let right_dur = orig.duration_frames - left_dur;
    let split_ratio = left_dur as f32 / orig.duration_frames as f32;

    let (left_wave, right_wave) = if orig.waveform_peaks.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        let idx = ((orig.waveform_peaks.len() as f32 * split_ratio).round() as usize)
            .clamp(1, orig.waveform_peaks.len().saturating_sub(1));
        (
            orig.waveform_peaks[..idx].to_vec(),
            orig.waveform_peaks[idx..].to_vec(),
        )
    };

    let right_clip = NleClip {
        id: new_id,
        title: format!("{} (B)", orig.title),
        start_frame: frame,
        duration_frames: right_dur,
        source_in_frame: orig.source_in_frame + left_dur,
        color: orig.color,
        opacity: orig.opacity,
        gain_db: orig.gain_db,
        speed: orig.speed,
        transition_in: orig.transition_in,
        waveform_peaks: right_wave,
    };

    orig.duration_frames = left_dur;
    orig.waveform_peaks = left_wave;
    track.clips.insert(pos + 1, right_clip);
    timeline.next_clip_id += 1;
    timeline.selected_clip = Some(new_id);
    Some(new_id)
}

/// Deletes `clip_id` and shifts all subsequent clips on the same track leftward
/// by the deleted clip's duration (magnetic ripple delete).
pub fn ripple_delete_clip(timeline: &mut NleTimeline, clip_id: u64) -> bool {
    for track in &mut timeline.tracks {
        if track.locked {
            continue;
        }
        if let Some(idx) = track.clips.iter().position(|c| c.id == clip_id) {
            let removed = track.clips.remove(idx);
            for c in &mut track.clips[idx..] {
                c.start_frame = (c.start_frame - removed.duration_frames).max(0);
            }
            if timeline.selected_clip == Some(clip_id) {
                timeline.selected_clip = None;
            }
            return true;
        }
    }
    false
}

/// Trims `clip_id`'s duration by `delta_frames` and ripples downstream clips on that track.
pub fn ripple_trim_out(timeline: &mut NleTimeline, clip_id: u64, delta_frames: i64) -> bool {
    for track in &mut timeline.tracks {
        if track.locked {
            continue;
        }
        if let Some(idx) = track.clips.iter().position(|c| c.id == clip_id) {
            let old_dur = track.clips[idx].duration_frames;
            let new_dur = (old_dur + delta_frames).max(4);
            let actual_delta = new_dur - old_dur;
            track.clips[idx].duration_frames = new_dur;
            for c in &mut track.clips[idx + 1..] {
                c.start_frame = (c.start_frame + actual_delta).max(0);
            }
            return true;
        }
    }
    false
}

/// Snaps `candidate_frame` to the playhead or any clip boundary within `threshold_frames`.
#[must_use]
pub fn magnetic_snap_frame(
    timeline: &NleTimeline,
    candidate_frame: i64,
    threshold_frames: i64,
) -> i64 {
    if !timeline.magnetic_snap {
        return candidate_frame.max(0);
    }
    let mut best = candidate_frame.max(0);
    let mut best_dist = threshold_frames + 1;

    let mut check = |target: i64| {
        let d = (candidate_frame - target).abs();
        if d <= threshold_frames && d < best_dist {
            best_dist = d;
            best = target;
        }
    };

    check(timeline.playhead_frame);
    for track in &timeline.tracks {
        for clip in &track.clips {
            check(clip.start_frame);
            check(clip.end_frame());
        }
    }
    best.max(0)
}

/// Computes graded RGB Parade waveform columns (`0.0..=1.0` per channel) for `cols` horizontal bins.
#[must_use]
pub fn compute_rgb_parade(grade: ColorGrade, playhead_frame: i64, cols: usize) -> Vec<[f32; 3]> {
    let n = cols.max(8);
    let phase = (playhead_frame as f32) * 0.08;
    (0..n)
        .map(|i| {
            let t = i as f32 / (n - 1) as f32;
            let base = [
                (0.45 + 0.32 * (t * 5.0 + phase).sin()).clamp(0.05, 0.95),
                (0.48 + 0.28 * (t * 4.2 + phase * 0.7 + 1.1).sin()).clamp(0.05, 0.95),
                (0.42 + 0.34 * (t * 3.6 + phase * 1.2 + 2.4).cos()).clamp(0.05, 0.95),
            ];
            grade.apply_rgb(base)
        })
        .collect()
}
